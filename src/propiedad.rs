//! Análisis de propiedad, primera parte: movimientos por último uso.
//!
//! Un valor compartido (un `Texto`, una `Lista`, una estructura...) se cuenta con `Rc`, y
//! cada lectura de una variable hace una copia del `Rc`, que suma uno al contador. Si la
//! lectura es la última vez que el programa usa esa variable, la copia sobra: el valor se
//! puede mover. Esta pasada encuentra esas lecturas con un análisis de variables vivas y las
//! marca como [`FormaExpresion::Mover`].
//!
//! El análisis recorre cada función de atrás hacia adelante, con el conjunto de variables
//! que todavía se van a leer. Las expresiones se recorren en el orden inverso al que las
//! evalúa el código generado, y los ciclos se resuelven con un punto fijo: una variable que
//! el cuerpo lee en la vuelta siguiente sigue viva al terminar la vuelta actual.
//!
//! Si este análisis se equivoca, rustc rechaza el programa ("use of moved value"): las
//! pruebas al azar y las diferenciales lo detectan.

use std::collections::HashSet;

use crate::ir::{Expresion, FormaExpresion, FormaSentencia, Fuente, Programa, Sentencia, Tipo};

type Vivas = HashSet<String>;

/// A dónde saltan `romper` y `continuar` dentro del ciclo actual.
#[derive(Clone)]
struct Ciclo {
    salida: Vivas,
    cabeza: Vivas,
}

pub fn mover_ultimos_usos(programa: &mut Programa) {
    for funcion in &mut programa.funciones {
        bloque(&mut funcion.cuerpo, Vivas::new(), None, true);
    }
}

/// Cómo se leen los valores compartidos de un programa.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Estadisticas {
    /// Lecturas que mueven el valor: su última lectura.
    pub movidas: usize,
    /// Lecturas por referencia, sin tocar el contador.
    pub prestadas: usize,
    /// Lecturas que copian el `Rc` y suman uno al contador.
    pub contadas: usize,
}

impl Estadisticas {
    pub fn total(&self) -> usize {
        self.movidas + self.prestadas + self.contadas
    }
}

pub fn estadisticas(programa: &Programa) -> Estadisticas {
    let mut conteo = Estadisticas::default();
    for funcion in &programa.funciones {
        for sentencia in &funcion.cuerpo {
            contar_sentencia(sentencia, &mut conteo);
        }
    }
    conteo
}

/// Las variables vivas antes del bloque, dadas las vivas después. Con `marcar`, también
/// cambia las últimas lecturas por movimientos; sin él, solo calcula (para los puntos fijos).
fn bloque(
    sentencias: &mut [Sentencia],
    mut vivas: Vivas,
    ciclo: Option<&Ciclo>,
    marcar: bool,
) -> Vivas {
    for sentencia in sentencias.iter_mut().rev() {
        vivas = sentencia_(sentencia, vivas, ciclo, marcar);
    }
    vivas
}

fn sentencia_(
    sentencia: &mut Sentencia,
    mut vivas: Vivas,
    ciclo: Option<&Ciclo>,
    marcar: bool,
) -> Vivas {
    let prestadas = &prestadas_en(sentencia);
    match &mut sentencia.forma {
        FormaSentencia::Expresion(expresion) => {
            expresion_(expresion, &mut vivas, marcar, prestadas);
            vivas
        }
        FormaSentencia::Declarar { nombre, valor, .. }
        | FormaSentencia::Asignar { nombre, valor } => {
            vivas.remove(nombre.as_str());
            expresion_(valor, &mut vivas, marcar, prestadas);
            vivas
        }
        // El orden de evaluación es el del generador: `a[i] = v` empieza por `v`, y
        // `a[i] += v` por `a` e `i`.
        FormaSentencia::AsignarIndice {
            objeto,
            indice,
            valor,
        } => {
            if usa_actual(valor) {
                expresion_(valor, &mut vivas, marcar, prestadas);
                expresion_(indice, &mut vivas, marcar, prestadas);
                expresion_(objeto, &mut vivas, marcar, prestadas);
            } else {
                expresion_(indice, &mut vivas, marcar, prestadas);
                expresion_(objeto, &mut vivas, marcar, prestadas);
                expresion_(valor, &mut vivas, marcar, prestadas);
            }
            vivas
        }
        FormaSentencia::AsignarCampo { objeto, valor, .. } => {
            if usa_actual(valor) {
                expresion_(valor, &mut vivas, marcar, prestadas);
                expresion_(objeto, &mut vivas, marcar, prestadas);
            } else {
                expresion_(objeto, &mut vivas, marcar, prestadas);
                expresion_(valor, &mut vivas, marcar, prestadas);
            }
            vivas
        }
        FormaSentencia::Si { ramas, sino } => {
            let despues = vivas;
            let mut siguiente = match sino {
                Some(cuerpo) => bloque(cuerpo, despues.clone(), ciclo, marcar),
                None => despues.clone(),
            };
            for (condicion, cuerpo) in ramas.iter_mut().rev() {
                let mut antes = bloque(cuerpo, despues.clone(), ciclo, marcar);
                antes.extend(siguiente);
                expresion_(condicion, &mut antes, marcar, prestadas);
                siguiente = antes;
            }
            siguiente
        }
        FormaSentencia::Mientras { condicion, cuerpo } => {
            let salida = vivas;
            let vuelta =
                |cuerpo: &mut [Sentencia], condicion: &mut Expresion, cabeza: &Vivas, marcar| {
                    let ciclo = Ciclo {
                        salida: salida.clone(),
                        cabeza: cabeza.clone(),
                    };
                    let mut antes = bloque(cuerpo, cabeza.clone(), Some(&ciclo), marcar);
                    antes.extend(salida.iter().cloned());
                    expresion_(condicion, &mut antes, marcar, prestadas);
                    antes
                };
            let cabeza = punto_fijo(|cabeza| vuelta(cuerpo, condicion, cabeza, false));
            if marcar {
                vuelta(cuerpo, condicion, &cabeza, true);
            }
            cabeza
        }
        FormaSentencia::Para {
            variable,
            inicio,
            fin,
            paso,
            cuerpo,
        } => {
            let variables = [variable.clone()];
            let mut cabeza = ciclo_con_variables(cuerpo, &variables, vivas, marcar);
            if let Some(paso) = paso {
                expresion_(paso, &mut cabeza, marcar, prestadas);
            }
            expresion_(fin, &mut cabeza, marcar, prestadas);
            expresion_(inicio, &mut cabeza, marcar, prestadas);
            cabeza
        }
        FormaSentencia::ParaEn {
            variables,
            coleccion,
            cuerpo,
        } => {
            let mut cabeza = ciclo_con_variables(cuerpo, variables, vivas, marcar);
            expresion_(coleccion, &mut cabeza, marcar, prestadas);
            cabeza
        }
        FormaSentencia::Coincidir { valor, casos } => {
            let despues = vivas;
            let mut antes = Vivas::new();
            for (patron, cuerpo) in casos.iter_mut() {
                let mut vivas_caso = bloque(cuerpo, despues.clone(), ciclo, marcar);
                if let crate::ir::Patron::Variante { enlaces, .. } = patron {
                    for (nombre, _) in enlaces.iter().flatten() {
                        vivas_caso.remove(nombre.as_str());
                    }
                }
                antes.extend(vivas_caso);
            }
            expresion_(valor, &mut antes, marcar, prestadas);
            antes
        }
        FormaSentencia::Regresa(valor) => {
            let mut vivas = Vivas::new();
            if let Some(valor) = valor {
                expresion_(valor, &mut vivas, marcar, prestadas);
            }
            vivas
        }
        FormaSentencia::Romper => ciclo.map(|c| c.salida.clone()).unwrap_or_default(),
        FormaSentencia::Continuar => ciclo.map(|c| c.cabeza.clone()).unwrap_or_default(),
    }
}

/// Un ciclo que asigna `variables` al empezar cada vuelta. Devuelve las vivas en la cabeza.
fn ciclo_con_variables(
    cuerpo: &mut [Sentencia],
    variables: &[String],
    salida: Vivas,
    marcar: bool,
) -> Vivas {
    let vuelta = |cuerpo: &mut [Sentencia], cabeza: &Vivas, marcar| {
        let ciclo = Ciclo {
            salida: salida.clone(),
            cabeza: cabeza.clone(),
        };
        let mut antes = bloque(cuerpo, cabeza.clone(), Some(&ciclo), marcar);
        for variable in variables {
            antes.remove(variable.as_str());
        }
        antes.extend(salida.iter().cloned());
        antes
    };
    let cabeza = punto_fijo(|cabeza| vuelta(cuerpo, cabeza, false));
    if marcar {
        vuelta(cuerpo, &cabeza, true);
    }
    cabeza
}

/// Repite `paso` desde el conjunto vacío hasta que deja de crecer.
fn punto_fijo(mut paso: impl FnMut(&Vivas) -> Vivas) -> Vivas {
    let mut actual = Vivas::new();
    loop {
        let siguiente = paso(&actual);
        if siguiente == actual {
            return actual;
        }
        actual = siguiente;
    }
}

/// Recorre una expresión en el orden inverso al de su evaluación.
fn expresion_(expresion: &mut Expresion, vivas: &mut Vivas, marcar: bool, prestadas: &Vivas) {
    let copia = expresion.tipo.es_copia();
    match &mut expresion.forma {
        FormaExpresion::Variable(nombre) | FormaExpresion::Mover(nombre) => {
            let nombre = nombre.clone();
            if marcar && !copia {
                expresion.forma = if vivas.contains(&nombre) || prestadas.contains(&nombre) {
                    FormaExpresion::Variable(nombre.clone())
                } else {
                    FormaExpresion::Mover(nombre.clone())
                };
            }
            vivas.insert(nombre);
        }
        FormaExpresion::Comprension {
            elemento,
            variables,
            fuente,
            condicion,
        } => {
            let salida = vivas.clone();
            let vuelta = |elemento: &mut Expresion,
                          condicion: &mut Option<Box<Expresion>>,
                          cabeza: &Vivas,
                          marcar| {
                let mut antes = cabeza.clone();
                expresion_(elemento, &mut antes, marcar, prestadas);
                antes.extend(cabeza.iter().cloned());
                if let Some(condicion) = condicion {
                    expresion_(condicion, &mut antes, marcar, prestadas);
                }
                for variable in variables.iter() {
                    antes.remove(variable.as_str());
                }
                antes.extend(salida.iter().cloned());
                antes
            };
            let cabeza = punto_fijo(|cabeza| vuelta(elemento, condicion, cabeza, false));
            if marcar {
                vuelta(elemento, condicion, &cabeza, true);
            }
            *vivas = cabeza;
            match &mut **fuente {
                Fuente::Coleccion(coleccion) => expresion_(coleccion, vivas, marcar, prestadas),
                Fuente::Rango { inicio, fin, paso } => {
                    if let Some(paso) = paso {
                        expresion_(paso, vivas, marcar, prestadas);
                    }
                    expresion_(fin, vivas, marcar, prestadas);
                    expresion_(inicio, vivas, marcar, prestadas);
                }
            }
        }
        FormaExpresion::Ordenar {
            lista,
            clave,
            descendente,
        } => {
            if let Some((parametro, cuerpo)) = clave {
                let salida = vivas.clone();
                let parametro = parametro.clone();
                let vuelta = |cuerpo: &mut Expresion, cabeza: &Vivas, marcar| {
                    let mut antes = cabeza.clone();
                    expresion_(cuerpo, &mut antes, marcar, prestadas);
                    antes.remove(parametro.as_str());
                    antes.extend(salida.iter().cloned());
                    antes
                };
                let cabeza = punto_fijo(|cabeza| vuelta(cuerpo, cabeza, false));
                if marcar {
                    vuelta(cuerpo, &cabeza, true);
                }
                *vivas = cabeza;
            }
            expresion_(descendente, vivas, marcar, prestadas);
            expresion_(lista, vivas, marcar, prestadas);
        }
        _ => {
            for hijo in hijos(expresion).into_iter().rev() {
                expresion_(hijo, vivas, marcar, prestadas);
            }
        }
    }
}

/// Las variables que el código generado presta (lee por referencia) en las expresiones
/// propias de la sentencia, sin contar sus bloques. Mientras dura el préstamo no se puede
/// mover la misma variable, así que en esa sentencia ninguna lectura suya se mueve.
fn prestadas_en(sentencia: &Sentencia) -> Vivas {
    let mut nombres = Vivas::new();
    let mut agregar = |expresion: &Expresion| {
        if let FormaExpresion::Variable(nombre) | FormaExpresion::Mover(nombre) = &expresion.forma {
            nombres.insert(nombre.clone());
        }
    };
    match &sentencia.forma {
        FormaSentencia::AsignarIndice { objeto, valor, .. }
        | FormaSentencia::AsignarCampo { objeto, valor, .. }
            if !usa_actual(valor) =>
        {
            agregar(objeto);
        }
        FormaSentencia::ParaEn { coleccion, .. } if coleccion.tipo == Tipo::Texto => {
            agregar(coleccion);
        }
        _ => {}
    }
    let mut pendientes: Vec<Expresion> = expresiones_propias(sentencia);
    while let Some(expresion) = pendientes.pop() {
        for prestada in prestados(&expresion) {
            agregar(prestada);
        }
        let copia = expresion;
        match &copia.forma {
            FormaExpresion::Comprension {
                elemento,
                fuente,
                condicion,
                ..
            } => {
                pendientes.push((**elemento).clone());
                if let Some(condicion) = condicion {
                    pendientes.push((**condicion).clone());
                }
                match &**fuente {
                    Fuente::Coleccion(coleccion) => {
                        if coleccion.tipo == Tipo::Texto {
                            agregar(coleccion);
                        }
                        pendientes.push(coleccion.clone());
                    }
                    Fuente::Rango { inicio, fin, paso } => {
                        pendientes.push(inicio.clone());
                        pendientes.push(fin.clone());
                        pendientes.extend(paso.iter().cloned());
                    }
                }
            }
            FormaExpresion::Ordenar {
                lista,
                clave,
                descendente,
            } => {
                pendientes.push((**lista).clone());
                pendientes.push((**descendente).clone());
                if let Some((_, cuerpo)) = clave {
                    pendientes.push((**cuerpo).clone());
                }
            }
            _ => pendientes.extend(hijos_ref(&copia).into_iter().cloned()),
        }
    }
    nombres
}

/// Los hijos directos de una expresión que el generador de Rust lee por referencia. Debe
/// coincidir con los lugares donde `generador` usa `prestado`.
pub fn prestados(expresion: &Expresion) -> Vec<&Expresion> {
    match &expresion.forma {
        FormaExpresion::Campo { objeto, .. } | FormaExpresion::Indice { objeto, .. } => {
            vec![objeto]
        }
        FormaExpresion::Longitud(valor) => vec![valor],
        FormaExpresion::Archivo { argumentos, .. } => argumentos.iter().collect(),
        FormaExpresion::Metodo {
            objeto,
            metodo,
            argumentos,
        } => {
            let mut lista: Vec<&Expresion> = Vec::new();
            match &objeto.tipo {
                Tipo::Texto => {
                    lista.push(objeto);
                    lista.extend(argumentos.iter());
                }
                Tipo::Lista(_) => {
                    lista.push(objeto);
                    if matches!(metodo.as_str(), "posicion" | "contar") {
                        lista.extend(argumentos.first());
                    }
                }
                Tipo::Diccionario(..) => {
                    lista.push(objeto);
                    if matches!(metodo.as_str(), "obtener" | "quitar") {
                        lista.extend(argumentos.first());
                    }
                }
                Tipo::Opcion(_) | Tipo::Resultado(..)
                    if matches!(
                        metodo.as_str(),
                        "es_algo" | "es_nada" | "es_ok" | "es_error"
                    ) =>
                {
                    lista.push(objeto);
                }
                _ => {}
            }
            lista
        }
        FormaExpresion::Ordenar { lista, .. } => vec![lista],
        FormaExpresion::Binaria {
            izquierda, derecha, ..
        } if !(izquierda.tipo.es_copia() && derecha.tipo.es_copia()) => {
            vec![izquierda, derecha]
        }
        FormaExpresion::Imprimir(valores) => valores.iter().collect(),
        FormaExpresion::Texto(partes) => partes
            .iter()
            .filter_map(|parte| match parte {
                crate::ir::Parte::Expresion(valor) => Some(valor),
                crate::ir::Parte::Literal(_) => None,
            })
            .collect(),
        FormaExpresion::ATexto(valor) if !valor.tipo.es_copia() && valor.tipo != Tipo::Texto => {
            vec![valor]
        }
        _ => vec![],
    }
}

/// Las expresiones de una sentencia, sin las de sus bloques.
fn expresiones_propias(sentencia: &Sentencia) -> Vec<Expresion> {
    match &sentencia.forma {
        FormaSentencia::Expresion(valor)
        | FormaSentencia::Declarar { valor, .. }
        | FormaSentencia::Asignar { valor, .. }
        | FormaSentencia::Regresa(Some(valor)) => vec![valor.clone()],
        FormaSentencia::AsignarIndice {
            objeto,
            indice,
            valor,
        } => vec![objeto.clone(), indice.clone(), valor.clone()],
        FormaSentencia::AsignarCampo { objeto, valor, .. } => vec![objeto.clone(), valor.clone()],
        FormaSentencia::Si { ramas, .. } => ramas.iter().map(|(c, _)| c.clone()).collect(),
        FormaSentencia::Mientras { condicion, .. } => vec![condicion.clone()],
        FormaSentencia::Para {
            inicio, fin, paso, ..
        } => {
            let mut lista = vec![inicio.clone(), fin.clone()];
            lista.extend(paso.iter().cloned());
            lista
        }
        FormaSentencia::ParaEn { coleccion, .. } => vec![coleccion.clone()],
        FormaSentencia::Coincidir { valor, .. } => vec![valor.clone()],
        FormaSentencia::Regresa(None) | FormaSentencia::Romper | FormaSentencia::Continuar => {
            vec![]
        }
    }
}

/// Las subexpresiones en el orden en que se evalúan.
fn hijos(expresion: &mut Expresion) -> Vec<&mut Expresion> {
    match &mut expresion.forma {
        FormaExpresion::Entero(_)
        | FormaExpresion::Decimal(_)
        | FormaExpresion::Booleano(_)
        | FormaExpresion::Variable(_)
        | FormaExpresion::Mover(_)
        | FormaExpresion::Actual
        | FormaExpresion::Nada => vec![],
        FormaExpresion::Texto(partes) => partes
            .iter_mut()
            .filter_map(|parte| match parte {
                crate::ir::Parte::Expresion(valor) => Some(valor),
                crate::ir::Parte::Literal(_) => None,
            })
            .collect(),
        FormaExpresion::Llamada {
            argumentos, orden, ..
        } => match orden {
            None => argumentos.iter_mut().collect(),
            Some(orden) => {
                let mut por_parametro: Vec<Option<&mut Expresion>> =
                    argumentos.iter_mut().map(Some).collect();
                orden
                    .iter()
                    .filter_map(|&parametro| por_parametro[parametro].take())
                    .collect()
            }
        },
        FormaExpresion::Imprimir(valores) | FormaExpresion::Lista(valores) => {
            valores.iter_mut().collect()
        }
        FormaExpresion::Diccionario(pares) => pares
            .iter_mut()
            .flat_map(|(clave, valor)| [clave, valor])
            .collect(),
        FormaExpresion::Construir { campos, .. } | FormaExpresion::Variante { campos, .. } => {
            campos.iter_mut().map(|(_, valor)| valor).collect()
        }
        FormaExpresion::ATexto(valor)
        | FormaExpresion::AEntero(valor)
        | FormaExpresion::ADecimal(valor)
        | FormaExpresion::Longitud(valor)
        | FormaExpresion::Algo(valor)
        | FormaExpresion::Ok(valor)
        | FormaExpresion::Error(valor)
        | FormaExpresion::Probar(valor)
        | FormaExpresion::Campo { objeto: valor, .. }
        | FormaExpresion::Unaria {
            operando: valor, ..
        } => vec![valor],
        FormaExpresion::Indice { objeto, indice } => vec![objeto, indice],
        FormaExpresion::Binaria {
            izquierda, derecha, ..
        } => vec![izquierda, derecha],
        FormaExpresion::Metodo {
            objeto, argumentos, ..
        } => std::iter::once(&mut **objeto)
            .chain(argumentos.iter_mut())
            .collect(),
        FormaExpresion::Archivo { argumentos, .. } => argumentos.iter_mut().collect(),
        FormaExpresion::Comprension { .. } | FormaExpresion::Ordenar { .. } => {
            unreachable!("las comprensiones y ordenar se recorren aparte")
        }
    }
}

fn usa_actual(expresion: &Expresion) -> bool {
    match &expresion.forma {
        FormaExpresion::Actual => true,
        FormaExpresion::Binaria {
            izquierda, derecha, ..
        } => usa_actual(izquierda) || usa_actual(derecha),
        FormaExpresion::ADecimal(valor) => usa_actual(valor),
        _ => false,
    }
}

fn contar_sentencia(sentencia: &Sentencia, conteo: &mut Estadisticas) {
    let prestada_aqui = |expresion: &Expresion| match &sentencia.forma {
        FormaSentencia::AsignarIndice { objeto, valor, .. }
        | FormaSentencia::AsignarCampo { objeto, valor, .. } => {
            !usa_actual(valor) && std::ptr::eq(objeto, expresion)
        }
        FormaSentencia::ParaEn { coleccion, .. } => {
            coleccion.tipo == Tipo::Texto && std::ptr::eq(coleccion, expresion)
        }
        _ => false,
    };
    let mut bloques: Vec<&[Sentencia]> = Vec::new();
    match &sentencia.forma {
        FormaSentencia::Si { ramas, sino } => {
            bloques.extend(ramas.iter().map(|(_, cuerpo)| cuerpo.as_slice()));
            bloques.extend(sino.iter().map(Vec::as_slice));
        }
        FormaSentencia::Mientras { cuerpo, .. }
        | FormaSentencia::Para { cuerpo, .. }
        | FormaSentencia::ParaEn { cuerpo, .. } => bloques.push(cuerpo),
        FormaSentencia::Coincidir { casos, .. } => {
            bloques.extend(casos.iter().map(|(_, cuerpo)| cuerpo.as_slice()));
        }
        _ => {}
    }
    for expresion in referencias_propias(sentencia) {
        contar_expresion(expresion, prestada_aqui(expresion), conteo);
    }
    for cuerpo in bloques {
        for sentencia in cuerpo {
            contar_sentencia(sentencia, conteo);
        }
    }
}

fn referencias_propias(sentencia: &Sentencia) -> Vec<&Expresion> {
    match &sentencia.forma {
        FormaSentencia::Expresion(valor)
        | FormaSentencia::Declarar { valor, .. }
        | FormaSentencia::Asignar { valor, .. }
        | FormaSentencia::Regresa(Some(valor)) => vec![valor],
        FormaSentencia::AsignarIndice {
            objeto,
            indice,
            valor,
        } => vec![objeto, indice, valor],
        FormaSentencia::AsignarCampo { objeto, valor, .. } => vec![objeto, valor],
        FormaSentencia::Si { ramas, .. } => ramas.iter().map(|(c, _)| c).collect(),
        FormaSentencia::Mientras { condicion, .. } => vec![condicion],
        FormaSentencia::Para {
            inicio, fin, paso, ..
        } => {
            let mut lista = vec![inicio, fin];
            lista.extend(paso.iter());
            lista
        }
        FormaSentencia::ParaEn { coleccion, .. } => vec![coleccion],
        FormaSentencia::Coincidir { valor, .. } => vec![valor],
        FormaSentencia::Regresa(None) | FormaSentencia::Romper | FormaSentencia::Continuar => {
            vec![]
        }
    }
}

fn contar_expresion(expresion: &Expresion, prestada: bool, conteo: &mut Estadisticas) {
    match &expresion.forma {
        FormaExpresion::Mover(_) => conteo.movidas += 1,
        FormaExpresion::Variable(_) if !expresion.tipo.es_copia() => {
            if prestada {
                conteo.prestadas += 1;
            } else {
                conteo.contadas += 1;
            }
        }
        FormaExpresion::Comprension {
            elemento,
            fuente,
            condicion,
            ..
        } => {
            contar_expresion(elemento, false, conteo);
            if let Some(condicion) = condicion {
                contar_expresion(condicion, false, conteo);
            }
            match &**fuente {
                Fuente::Coleccion(coleccion) => {
                    contar_expresion(coleccion, coleccion.tipo == Tipo::Texto, conteo);
                }
                Fuente::Rango { inicio, fin, paso } => {
                    contar_expresion(inicio, false, conteo);
                    contar_expresion(fin, false, conteo);
                    if let Some(paso) = paso {
                        contar_expresion(paso, false, conteo);
                    }
                }
            }
        }
        FormaExpresion::Ordenar {
            lista,
            clave,
            descendente,
        } => {
            contar_expresion(lista, true, conteo);
            contar_expresion(descendente, false, conteo);
            if let Some((_, cuerpo)) = clave {
                contar_expresion(cuerpo, false, conteo);
            }
        }
        _ => {
            let prestados = prestados(expresion);
            for hijo in hijos_ref(expresion) {
                let es_prestado = prestados.iter().any(|p| std::ptr::eq(*p, hijo));
                contar_expresion(hijo, es_prestado, conteo);
            }
        }
    }
}

/// Como [`hijos`], para leer sin modificar.
pub(crate) fn hijos_ref(expresion: &Expresion) -> Vec<&Expresion> {
    match &expresion.forma {
        FormaExpresion::Entero(_)
        | FormaExpresion::Decimal(_)
        | FormaExpresion::Booleano(_)
        | FormaExpresion::Variable(_)
        | FormaExpresion::Mover(_)
        | FormaExpresion::Actual
        | FormaExpresion::Nada
        | FormaExpresion::Comprension { .. }
        | FormaExpresion::Ordenar { .. } => vec![],
        FormaExpresion::Texto(partes) => partes
            .iter()
            .filter_map(|parte| match parte {
                crate::ir::Parte::Expresion(valor) => Some(valor),
                crate::ir::Parte::Literal(_) => None,
            })
            .collect(),
        FormaExpresion::Llamada { argumentos, .. }
        | FormaExpresion::Imprimir(argumentos)
        | FormaExpresion::Lista(argumentos)
        | FormaExpresion::Archivo { argumentos, .. } => argumentos.iter().collect(),
        FormaExpresion::Diccionario(pares) => pares
            .iter()
            .flat_map(|(clave, valor)| [clave, valor])
            .collect(),
        FormaExpresion::Construir { campos, .. } | FormaExpresion::Variante { campos, .. } => {
            campos.iter().map(|(_, valor)| valor).collect()
        }
        FormaExpresion::ATexto(valor)
        | FormaExpresion::AEntero(valor)
        | FormaExpresion::ADecimal(valor)
        | FormaExpresion::Longitud(valor)
        | FormaExpresion::Algo(valor)
        | FormaExpresion::Ok(valor)
        | FormaExpresion::Error(valor)
        | FormaExpresion::Probar(valor)
        | FormaExpresion::Campo { objeto: valor, .. }
        | FormaExpresion::Unaria {
            operando: valor, ..
        } => vec![valor],
        FormaExpresion::Indice { objeto, indice } => vec![objeto, indice],
        FormaExpresion::Binaria {
            izquierda, derecha, ..
        } => vec![izquierda, derecha],
        FormaExpresion::Metodo {
            objeto, argumentos, ..
        } => std::iter::once(&**objeto)
            .chain(argumentos.iter())
            .collect(),
    }
}
