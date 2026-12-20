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

/// Decide qué parámetros puede recibir prestados cada función: los compartidos que solo se
/// leen por referencia, nunca se reasignan y, si se pasan a otra función, esa también los
/// recibe prestados. Es un punto fijo entre funciones: empieza suponiendo que todos se
/// prestan y descarta los que escapan hasta que nada cambia, así que una función recursiva
/// también puede prestar.
pub fn prestar_parametros(programa: &mut Programa) {
    use std::collections::HashMap;
    let mut prestados: HashMap<String, Vec<bool>> = programa
        .funciones
        .iter()
        .map(|f| {
            let marcas = f
                .parametros
                .iter()
                .map(|(_, tipo)| !tipo.es_copia())
                .collect();
            (f.nombre.clone(), marcas)
        })
        .collect();
    loop {
        for funcion in &mut programa.funciones {
            for sentencia in &mut funcion.cuerpo {
                marcar_referencias(sentencia, &prestados);
            }
        }
        let mut cambio = false;
        for funcion in &programa.funciones {
            for (indice, (parametro, _)) in funcion.parametros.iter().enumerate() {
                if prestados[&funcion.nombre][indice] && escapa(&funcion.cuerpo, parametro) {
                    prestados.get_mut(&funcion.nombre).expect("existe")[indice] = false;
                    cambio = true;
                }
            }
        }
        if !cambio {
            break;
        }
    }
    for funcion in &mut programa.funciones {
        funcion.prestados = prestados[&funcion.nombre].clone();
        let nombres: Vivas = funcion
            .parametros
            .iter()
            .zip(&funcion.prestados)
            .filter(|(_, prestado)| **prestado)
            .map(|((nombre, _), _)| nombre.clone())
            .collect();
        if !nombres.is_empty() {
            for sentencia in &mut funcion.cuerpo {
                visitar_sentencia(sentencia, &mut |expresion| {
                    if let FormaExpresion::Variable(nombre) | FormaExpresion::Mover(nombre) =
                        &expresion.forma
                        && nombres.contains(nombre)
                    {
                        expresion.forma = FormaExpresion::Prestado(nombre.clone());
                    }
                });
            }
        }
    }
}

/// Pone en cada llamada qué argumentos se pasan prestados.
fn marcar_referencias(
    sentencia: &mut Sentencia,
    prestados: &std::collections::HashMap<String, Vec<bool>>,
) {
    visitar_sentencia(sentencia, &mut |expresion| {
        if let FormaExpresion::Llamada {
            nombre,
            referencias,
            ..
        }
        | FormaExpresion::FuncionNombrada {
            nombre,
            referencias,
        } = &mut expresion.forma
            && let Some(marcas) = prestados.get(nombre)
        {
            referencias.clone_from(marcas);
        }
    });
}

/// Si el parámetro sale del préstamo: se reasigna, o alguna lectura lo necesita por valor.
fn escapa(cuerpo: &[Sentencia], parametro: &str) -> bool {
    cuerpo.iter().any(|sentencia| {
        let mut bloques: Vec<&[Sentencia]> = Vec::new();
        let mut raices: Vec<(&Expresion, bool)> = Vec::new();
        match &sentencia.forma {
            FormaSentencia::Declarar { nombre, .. } | FormaSentencia::Asignar { nombre, .. }
                if nombre == parametro =>
            {
                return true;
            }
            FormaSentencia::AsignarIndice { objeto, valor, .. }
            | FormaSentencia::AsignarCampo { objeto, valor, .. } => {
                raices.push((objeto, se_presta_al_asignar(objeto, valor)));
            }
            FormaSentencia::ParaEn {
                coleccion, cuerpo, ..
            } => {
                raices.push((coleccion, se_presta_al_recorrer(coleccion, cuerpo)));
            }
            _ => {}
        }
        for raiz in referencias_propias(sentencia) {
            if !raices.iter().any(|(r, _)| std::ptr::eq(*r, raiz)) {
                raices.push((raiz, false));
            }
        }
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
        raices
            .iter()
            .any(|(raiz, prestada)| lectura_por_valor(raiz, parametro, *prestada))
            || bloques.iter().any(|cuerpo| escapa(cuerpo, parametro))
    })
}

/// Si la expresión lee `parametro` en algún lugar donde se necesita por valor.
fn lectura_por_valor(expresion: &Expresion, parametro: &str, prestada: bool) -> bool {
    match &expresion.forma {
        FormaExpresion::Variable(nombre)
        | FormaExpresion::Mover(nombre)
        | FormaExpresion::Prestado(nombre) => nombre == parametro && !prestada,
        FormaExpresion::Comprension {
            elemento,
            fuente,
            condicion,
            ..
        } => {
            lectura_por_valor(elemento, parametro, false)
                || condicion
                    .as_ref()
                    .is_some_and(|c| lectura_por_valor(c, parametro, false))
                || match &**fuente {
                    Fuente::Coleccion(coleccion) => lectura_por_valor(coleccion, parametro, true),
                    Fuente::Rango { inicio, fin, paso } => {
                        lectura_por_valor(inicio, parametro, false)
                            || lectura_por_valor(fin, parametro, false)
                            || paso
                                .as_ref()
                                .is_some_and(|p| lectura_por_valor(p, parametro, false))
                    }
                }
        }
        FormaExpresion::Ordenar {
            lista,
            clave,
            descendente,
        } => {
            lectura_por_valor(lista, parametro, true)
                || lectura_por_valor(descendente, parametro, false)
                || clave
                    .as_ref()
                    .is_some_and(|(_, cuerpo)| lectura_por_valor(cuerpo, parametro, false))
        }
        _ => {
            let prestados = prestados(expresion);
            hijos_ref(expresion).into_iter().any(|hijo| {
                let prestada = prestados.iter().any(|p| std::ptr::eq(*p, hijo));
                lectura_por_valor(hijo, parametro, prestada)
            })
        }
    }
}

/// Aplica `f` a cada expresión de la sentencia y de sus bloques, de afuera hacia adentro.
fn visitar_sentencia(sentencia: &mut Sentencia, f: &mut impl FnMut(&mut Expresion)) {
    let (expresiones, bloques): (Vec<&mut Expresion>, Vec<&mut Vec<Sentencia>>) =
        match &mut sentencia.forma {
            FormaSentencia::Expresion(valor)
            | FormaSentencia::Declarar { valor, .. }
            | FormaSentencia::Asignar { valor, .. }
            | FormaSentencia::Regresa(Some(valor)) => (vec![valor], vec![]),
            FormaSentencia::AsignarIndice {
                objeto,
                indice,
                valor,
            } => (vec![objeto, indice, valor], vec![]),
            FormaSentencia::AsignarCampo { objeto, valor, .. } => (vec![objeto, valor], vec![]),
            FormaSentencia::Si { ramas, sino } => {
                let mut expresiones = Vec::new();
                let mut bloques = Vec::new();
                for (condicion, cuerpo) in ramas.iter_mut() {
                    expresiones.push(condicion);
                    bloques.push(cuerpo);
                }
                bloques.extend(sino.iter_mut());
                (expresiones, bloques)
            }
            FormaSentencia::Mientras { condicion, cuerpo } => (vec![condicion], vec![cuerpo]),
            FormaSentencia::Para {
                inicio,
                fin,
                paso,
                cuerpo,
                ..
            } => {
                let mut expresiones = vec![inicio, fin];
                expresiones.extend(paso.iter_mut());
                (expresiones, vec![cuerpo])
            }
            FormaSentencia::ParaEn {
                coleccion, cuerpo, ..
            } => (vec![coleccion], vec![cuerpo]),
            FormaSentencia::Coincidir { valor, casos } => (
                vec![valor],
                casos.iter_mut().map(|(_, cuerpo)| cuerpo).collect(),
            ),
            FormaSentencia::Regresa(None) | FormaSentencia::Romper | FormaSentencia::Continuar => {
                (vec![], vec![])
            }
        };
    for expresion in expresiones {
        visitar_expresion(expresion, f);
    }
    for cuerpo in bloques {
        for sentencia in cuerpo.iter_mut() {
            visitar_sentencia(sentencia, f);
        }
    }
}

fn visitar_expresion(expresion: &mut Expresion, f: &mut impl FnMut(&mut Expresion)) {
    f(expresion);
    match &mut expresion.forma {
        FormaExpresion::Comprension {
            elemento,
            fuente,
            condicion,
            ..
        } => {
            visitar_expresion(elemento, f);
            if let Some(condicion) = condicion {
                visitar_expresion(condicion, f);
            }
            match &mut **fuente {
                Fuente::Coleccion(coleccion) => visitar_expresion(coleccion, f),
                Fuente::Rango { inicio, fin, paso } => {
                    visitar_expresion(inicio, f);
                    visitar_expresion(fin, f);
                    if let Some(paso) = paso {
                        visitar_expresion(paso, f);
                    }
                }
            }
        }
        FormaExpresion::Anonima {
            capturas, cuerpo, ..
        } => {
            for (_, valor) in capturas {
                visitar_expresion(valor, f);
            }
            visitar_expresion(cuerpo, f);
        }
        FormaExpresion::Ordenar {
            lista,
            clave,
            descendente,
        } => {
            visitar_expresion(lista, f);
            visitar_expresion(descendente, f);
            if let Some((_, cuerpo)) = clave {
                visitar_expresion(cuerpo, f);
            }
        }
        _ => {
            for hijo in hijos(expresion) {
                visitar_expresion(hijo, f);
            }
        }
    }
}

pub fn mover_ultimos_usos(programa: &mut Programa) {
    for funcion in &mut programa.funciones {
        bloque(&mut funcion.cuerpo, Vivas::new(), None, true, &Vivas::new());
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
/// `externas` son variables prestadas durante todo el bloque (la lista que recorre un `para`).
fn bloque(
    sentencias: &mut [Sentencia],
    mut vivas: Vivas,
    ciclo: Option<&Ciclo>,
    marcar: bool,
    externas: &Vivas,
) -> Vivas {
    for sentencia in sentencias.iter_mut().rev() {
        vivas = sentencia_(sentencia, vivas, ciclo, marcar, externas);
    }
    vivas
}

fn sentencia_(
    sentencia: &mut Sentencia,
    mut vivas: Vivas,
    ciclo: Option<&Ciclo>,
    marcar: bool,
    externas: &Vivas,
) -> Vivas {
    let mut prestadas = prestadas_en(sentencia);
    prestadas.extend(externas.iter().cloned());
    let prestadas = &prestadas;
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
                Some(cuerpo) => bloque(cuerpo, despues.clone(), ciclo, marcar, externas),
                None => despues.clone(),
            };
            for (condicion, cuerpo) in ramas.iter_mut().rev() {
                let mut antes = bloque(cuerpo, despues.clone(), ciclo, marcar, externas);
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
                    let mut antes = bloque(cuerpo, cabeza.clone(), Some(&ciclo), marcar, externas);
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
            ..
        } => {
            let variables = [variable.clone()];
            let mut cabeza = ciclo_con_variables(cuerpo, &variables, vivas, marcar, externas);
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
            // La colección queda prestada durante todo el ciclo: no se puede mover adentro.
            let mut dentro = externas.clone();
            if let Some(nombre) = coleccion_prestada(coleccion, cuerpo) {
                dentro.insert(nombre);
            }
            let mut cabeza = ciclo_con_variables(cuerpo, variables, vivas, marcar, &dentro);
            expresion_(coleccion, &mut cabeza, marcar, prestadas);
            cabeza
        }
        FormaSentencia::Coincidir { valor, casos } => {
            let despues = vivas;
            let mut antes = Vivas::new();
            for (patron, cuerpo) in casos.iter_mut() {
                let mut vivas_caso = bloque(cuerpo, despues.clone(), ciclo, marcar, externas);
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
    externas: &Vivas,
) -> Vivas {
    let vuelta = |cuerpo: &mut [Sentencia], cabeza: &Vivas, marcar| {
        let ciclo = Ciclo {
            salida: salida.clone(),
            cabeza: cabeza.clone(),
        };
        let mut antes = bloque(cuerpo, cabeza.clone(), Some(&ciclo), marcar, externas);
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

/// Si un `para` puede recorrer su colección prestada, el nombre de la variable que presta
/// (si la colección es una variable). No se puede si el cuerpo reasigna esa variable.
pub fn coleccion_prestada(coleccion: &Expresion, cuerpo: &[Sentencia]) -> Option<String> {
    match &coleccion.forma {
        FormaExpresion::Variable(nombre) | FormaExpresion::Mover(nombre)
            if !asigna_variable(cuerpo, nombre) =>
        {
            Some(nombre.clone())
        }
        _ => None,
    }
}

/// Si un `para` recorre su colección prestada: siempre, salvo que la colección sea una
/// variable que el cuerpo reasigna (entonces recorre una copia, como Python).
pub fn se_presta_al_recorrer(coleccion: &Expresion, cuerpo: &[Sentencia]) -> bool {
    match &coleccion.forma {
        FormaExpresion::Variable(nombre) | FormaExpresion::Mover(nombre) => {
            !asigna_variable(cuerpo, nombre)
        }
        _ => true,
    }
}

/// Si algún lugar del bloque (o de sus bloques) asigna un valor nuevo a la variable.
pub fn asigna_variable(cuerpo: &[Sentencia], nombre: &str) -> bool {
    cuerpo.iter().any(|sentencia| match &sentencia.forma {
        FormaSentencia::Declarar { nombre: n, .. } | FormaSentencia::Asignar { nombre: n, .. } => {
            n == nombre
        }
        FormaSentencia::Si { ramas, sino } => {
            ramas.iter().any(|(_, c)| asigna_variable(c, nombre))
                || sino.as_ref().is_some_and(|c| asigna_variable(c, nombre))
        }
        FormaSentencia::Mientras { cuerpo, .. }
        | FormaSentencia::Para { cuerpo, .. }
        | FormaSentencia::ParaEn { cuerpo, .. } => asigna_variable(cuerpo, nombre),
        FormaSentencia::Coincidir { casos, .. } => {
            casos.iter().any(|(_, c)| asigna_variable(c, nombre))
        }
        _ => false,
    })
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
            if se_presta_al_asignar(objeto, valor) =>
        {
            agregar(objeto);
        }
        FormaSentencia::ParaEn {
            coleccion, cuerpo, ..
        } if se_presta_al_recorrer(coleccion, cuerpo) => {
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
                        agregar(coleccion);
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
        FormaExpresion::Biblioteca { argumentos, .. } => argumentos
            .iter()
            .filter(|argumento| !argumento.tipo.es_copia())
            .collect(),
        FormaExpresion::Externa { argumentos, .. } => argumentos
            .iter()
            .filter(|argumento| argumento.tipo == Tipo::Texto)
            .collect(),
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
        FormaExpresion::Llamada {
            argumentos,
            referencias,
            ..
        } => argumentos
            .iter()
            .zip(referencias)
            .filter(|(_, referencia)| **referencia)
            .map(|(argumento, _)| argumento)
            .collect(),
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
        | FormaExpresion::Prestado(_)
        | FormaExpresion::Actual
        | FormaExpresion::Argumentos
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
        FormaExpresion::Tupla(elementos) => elementos.iter_mut().collect(),
        FormaExpresion::ElementoTupla { tupla, .. } => vec![tupla],
        FormaExpresion::FuncionNombrada { .. } => vec![],
        // El cuerpo corre después, con sus propias copias: solo cuentan las capturas.
        FormaExpresion::Anonima { capturas, .. } => {
            capturas.iter_mut().map(|(_, valor)| valor).collect()
        }
        FormaExpresion::LlamarValor {
            funcion,
            argumentos,
        } => std::iter::once(&mut **funcion)
            .chain(argumentos.iter_mut())
            .collect(),
        FormaExpresion::Binaria {
            izquierda, derecha, ..
        } => vec![izquierda, derecha],
        FormaExpresion::Metodo {
            objeto, argumentos, ..
        } => std::iter::once(&mut **objeto)
            .chain(argumentos.iter_mut())
            .collect(),
        FormaExpresion::Archivo { argumentos, .. }
        | FormaExpresion::Biblioteca { argumentos, .. }
        | FormaExpresion::Externa { argumentos, .. } => argumentos.iter_mut().collect(),
        FormaExpresion::Comprension { .. } | FormaExpresion::Ordenar { .. } => {
            unreachable!("las comprensiones y ordenar se recorren aparte")
        }
    }
}

/// Si `objeto[i] = valor` u `objeto.campo = valor` toma el objeto prestado. Con `+=` (el
/// valor usa el actual) el objeto se evalúa antes que el valor, como en Python; si el objeto
/// es una variable, ninguna expresión puede reasignarla en medio, así que basta prestarla.
pub fn se_presta_al_asignar(objeto: &Expresion, valor: &Expresion) -> bool {
    !usa_actual(valor)
        || matches!(
            objeto.forma,
            FormaExpresion::Variable(_) | FormaExpresion::Mover(_) | FormaExpresion::Prestado(_)
        )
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
            se_presta_al_asignar(objeto, valor) && std::ptr::eq(objeto, expresion)
        }
        FormaSentencia::ParaEn {
            coleccion, cuerpo, ..
        } => se_presta_al_recorrer(coleccion, cuerpo) && std::ptr::eq(coleccion, expresion),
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
        FormaExpresion::Prestado(_) => conteo.prestadas += 1,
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
                Fuente::Coleccion(coleccion) => contar_expresion(coleccion, true, conteo),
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
        | FormaExpresion::Prestado(_)
        | FormaExpresion::Actual
        | FormaExpresion::Argumentos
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
        | FormaExpresion::Archivo { argumentos, .. }
        | FormaExpresion::Biblioteca { argumentos, .. }
        | FormaExpresion::Externa { argumentos, .. } => argumentos.iter().collect(),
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
        FormaExpresion::Tupla(elementos) => elementos.iter().collect(),
        FormaExpresion::ElementoTupla { tupla, .. } => vec![tupla],
        FormaExpresion::FuncionNombrada { .. } => vec![],
        FormaExpresion::Anonima { capturas, .. } => {
            capturas.iter().map(|(_, valor)| valor).collect()
        }
        FormaExpresion::LlamarValor {
            funcion,
            argumentos,
        } => std::iter::once(&**funcion)
            .chain(argumentos.iter())
            .collect(),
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
