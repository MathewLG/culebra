//! Paralelismo automático.
//!
//! Un `para i en rango(...)` se reparte entre los núcleos cuando el compilador demuestra que
//! sus vueltas son independientes: cada vuelta solo lee números y listas de números que el
//! ciclo no modifica, y termina escribiendo su resultado en su propio elemento, `lista[i]`.
//! Así cada vuelta se puede calcular en cualquier hilo y en cualquier orden, y escribir los
//! resultados después, en orden, da exactamente lo mismo que el ciclo en secuencia.
//!
//! Los valores compartidos de Culebra usan `Rc`, que no puede cruzar entre hilos. Por eso solo
//! entran números (`Entero`, `Decimal`, `Booleano`) y listas de números, que el hilo lee como
//! una rebanada prestada (`&[T]`).

use std::collections::{HashMap, HashSet};

use crate::ir::{Expresion, FormaExpresion, FormaSentencia, Programa, Sentencia, Tipo};

/// Las funciones de la biblioteca estándar que solo calculan con números y se pueden llamar
/// desde cualquier hilo.
const PURAS: &[&str] = &[
    "abs_entero",
    "abs_decimal",
    "redondear",
    "redondear_a",
    "mate_pi",
    "mate_e",
    "mate_raiz",
    "mate_piso",
    "mate_techo",
    "mate_seno",
    "mate_coseno",
    "mate_tangente",
    "mate_exp",
    "mate_log",
    "mate_log10",
];

/// Lo que el generador necesita para repartir un ciclo.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    /// La lista donde cada vuelta escribe su elemento.
    pub escrita: Expresion,
    /// Las listas que el cuerpo solo lee, sin repetir, en el orden en que aparecen.
    pub leidas: Vec<Expresion>,
}

fn es_numero(tipo: &Tipo) -> bool {
    matches!(tipo, Tipo::Entero | Tipo::Decimal | Tipo::Booleano)
}

fn es_lista_de_numeros(tipo: &Tipo) -> bool {
    matches!(tipo, Tipo::Lista(elemento) if es_numero(elemento))
}

fn nombre_de(expresion: &Expresion) -> Option<&str> {
    match &expresion.forma {
        FormaExpresion::Variable(nombre)
        | FormaExpresion::Mover(nombre)
        | FormaExpresion::Prestado(nombre) => Some(nombre),
        _ => None,
    }
}

/// Las funciones que se pueden llamar desde cualquier hilo: reciben y regresan números, y su
/// cuerpo solo calcula (sin listas, sin imprimir, sin archivos) y llama a otras funciones así.
pub fn funciones_puras(programa: &Programa) -> HashSet<String> {
    let mut puras: HashSet<String> = programa
        .funciones
        .iter()
        .filter(|f| es_numero(&f.retorno) && f.parametros.iter().all(|(_, tipo)| es_numero(tipo)))
        .map(|f| f.nombre.clone())
        .collect();
    loop {
        let antes = puras.len();
        for funcion in &programa.funciones {
            if !puras.contains(&funcion.nombre) {
                continue;
            }
            let mut revision = Revision {
                puras: &puras,
                variable: None,
                escrita: None,
                leidas: Vec::new(),
                trabajo: false,
                en_funcion: true,
            };
            let locales = funcion.parametros.iter().map(|(n, _)| n.clone()).collect();
            if revision.bloque(&funcion.cuerpo, locales, 0).is_err() {
                puras.remove(&funcion.nombre);
            }
        }
        if puras.len() == antes {
            return puras;
        }
    }
}

/// Decide si un ciclo se reparte. El error explica, en español, por qué no.
pub fn planear(sentencia: &Sentencia, puras: &HashSet<String>) -> Result<Plan, String> {
    let FormaSentencia::Para {
        variable,
        paso,
        cuerpo,
        en_secuencia,
        ..
    } = &sentencia.forma
    else {
        return Err("solo se reparten ciclos sobre un rango".to_string());
    };
    if *en_secuencia {
        return Err("pediste que vaya en secuencia".to_string());
    }
    if paso.is_some() {
        return Err("el rango tiene paso; por ahora solo se reparten rangos de uno en uno".into());
    }
    let Some((ultima, antes)) = cuerpo.split_last() else {
        return Err("el ciclo está vacío".to_string());
    };
    let FormaSentencia::AsignarIndice {
        objeto,
        indice,
        valor,
    } = &ultima.forma
    else {
        return Err(
            "la última sentencia no guarda el resultado de la vuelta en lista[i]".to_string(),
        );
    };
    let Some(escrita) = nombre_de(objeto).filter(|_| es_lista_de_numeros(&objeto.tipo)) else {
        return Err("el resultado no se guarda en una lista de números".to_string());
    };
    if nombre_de(indice) != Some(variable.as_str()) {
        return Err(format!(
            "el resultado no se guarda en el elemento de esta vuelta, lista[{variable}]"
        ));
    }

    let mut revision = Revision {
        puras,
        variable: Some(variable),
        escrita: Some(escrita),
        leidas: Vec::new(),
        trabajo: false,
        en_funcion: false,
    };
    let mut locales: HashSet<String> = HashSet::from([variable.clone()]);
    for sentencia in antes {
        revision.sentencia(sentencia, &mut locales, 0)?;
    }
    revision.expresion(valor, &locales)?;
    if !revision.trabajo {
        return Err(
            "cada vuelta hace muy poco trabajo; repartirlo costaría más que hacerlo".to_string(),
        );
    }
    Ok(Plan {
        escrita: objeto.clone(),
        leidas: revision.leidas,
    })
}

struct Revision<'a> {
    puras: &'a HashSet<String>,
    /// La variable del ciclo que se reparte, que el cuerpo no puede reasignar.
    variable: Option<&'a str>,
    /// La lista que escribe la última sentencia, que el cuerpo no puede leer.
    escrita: Option<&'a str>,
    leidas: Vec<Expresion>,
    /// Si hay un ciclo anidado o una llamada: si no, la vuelta es demasiado corta.
    trabajo: bool,
    /// Dentro de una función pura se permite `regresa`.
    en_funcion: bool,
}

impl Revision<'_> {
    fn bloque(
        &mut self,
        sentencias: &[Sentencia],
        mut locales: HashSet<String>,
        ciclos: usize,
    ) -> Result<(), String> {
        for sentencia in sentencias {
            self.sentencia(sentencia, &mut locales, ciclos)?;
        }
        Ok(())
    }

    fn sentencia(
        &mut self,
        sentencia: &Sentencia,
        locales: &mut HashSet<String>,
        ciclos: usize,
    ) -> Result<(), String> {
        match &sentencia.forma {
            FormaSentencia::Declarar {
                nombre,
                tipo,
                valor,
            } => {
                if !es_numero(tipo) {
                    return Err(format!(
                        "la línea {} crea la variable '{nombre}' de tipo {}",
                        sentencia.linea,
                        tipo.nombre()
                    ));
                }
                self.expresion(valor, locales)?;
                locales.insert(nombre.clone());
            }
            FormaSentencia::Asignar { nombre, valor } => {
                if Some(nombre.as_str()) == self.variable {
                    return Err(format!(
                        "la línea {} cambia la variable del ciclo, '{nombre}'",
                        sentencia.linea
                    ));
                }
                if !locales.contains(nombre) {
                    return Err(format!(
                        "la línea {} cambia '{nombre}', que viene de afuera del ciclo: \
                         una vuelta depende de la anterior",
                        sentencia.linea
                    ));
                }
                self.expresion(valor, locales)?;
            }
            FormaSentencia::Si { ramas, sino } => {
                for (condicion, cuerpo) in ramas {
                    self.expresion(condicion, locales)?;
                    self.bloque(cuerpo, locales.clone(), ciclos)?;
                }
                if let Some(cuerpo) = sino {
                    self.bloque(cuerpo, locales.clone(), ciclos)?;
                }
            }
            FormaSentencia::Mientras { condicion, cuerpo } => {
                self.trabajo = true;
                self.expresion(condicion, locales)?;
                self.bloque(cuerpo, locales.clone(), ciclos + 1)?;
            }
            FormaSentencia::Para {
                variable,
                inicio,
                fin,
                paso,
                cuerpo,
                ..
            } => {
                self.trabajo = true;
                self.expresion(inicio, locales)?;
                self.expresion(fin, locales)?;
                if let Some(paso) = paso {
                    self.expresion(paso, locales)?;
                }
                let mut dentro = locales.clone();
                dentro.insert(variable.clone());
                self.bloque(cuerpo, dentro, ciclos + 1)?;
            }
            FormaSentencia::Romper | FormaSentencia::Continuar if ciclos > 0 => {}
            FormaSentencia::Romper | FormaSentencia::Continuar => {
                return Err(format!(
                    "la línea {} sale de la vuelta antes de guardar su resultado",
                    sentencia.linea
                ));
            }
            FormaSentencia::Regresa(Some(valor)) if self.en_funcion => {
                self.expresion(valor, locales)?;
            }
            FormaSentencia::Expresion(Expresion {
                forma: FormaExpresion::Imprimir(_),
                ..
            }) => {
                return Err(format!(
                    "la línea {} imprime, y la salida tiene que salir en orden",
                    sentencia.linea
                ));
            }
            _ => {
                return Err(format!(
                    "la línea {} hace algo que no se puede repartir entre hilos",
                    sentencia.linea
                ));
            }
        }
        Ok(())
    }

    fn expresion(
        &mut self,
        expresion: &Expresion,
        locales: &HashSet<String>,
    ) -> Result<(), String> {
        match &expresion.forma {
            FormaExpresion::Entero(_)
            | FormaExpresion::Decimal(_)
            | FormaExpresion::Booleano(_) => Ok(()),
            FormaExpresion::Variable(nombre)
            | FormaExpresion::Mover(nombre)
            | FormaExpresion::Prestado(nombre) => {
                if es_numero(&expresion.tipo) {
                    Ok(())
                } else {
                    Err(format!(
                        "usa '{nombre}', de tipo {}, que no se puede compartir entre hilos",
                        expresion.tipo.nombre()
                    ))
                }
            }
            FormaExpresion::Indice { objeto, indice } => {
                self.lista_leida(objeto, locales)?;
                self.expresion(indice, locales)
            }
            FormaExpresion::Longitud(valor) => self.lista_leida(valor, locales),
            FormaExpresion::Llamada {
                nombre, argumentos, ..
            } => {
                if !self.puras.contains(nombre) {
                    return Err(format!(
                        "llama a '{nombre}', que no solo calcula con números"
                    ));
                }
                self.trabajo = true;
                argumentos
                    .iter()
                    .try_for_each(|argumento| self.expresion(argumento, locales))
            }
            FormaExpresion::ADecimal(valor) | FormaExpresion::AEntero(valor) => {
                self.expresion(valor, locales)
            }
            FormaExpresion::Binaria {
                izquierda, derecha, ..
            } => {
                self.expresion(izquierda, locales)?;
                self.expresion(derecha, locales)
            }
            FormaExpresion::Unaria { operando, .. } => self.expresion(operando, locales),
            FormaExpresion::Imprimir(_) => {
                Err("imprime, y la salida tiene que salir en orden".to_string())
            }
            FormaExpresion::Archivo { .. } => Err("usa archivos".to_string()),
            FormaExpresion::Argumentos => Err("lee los argumentos del programa".to_string()),
            FormaExpresion::Biblioteca {
                funcion,
                argumentos,
            } if PURAS.contains(&funcion.as_str()) => {
                self.trabajo = true;
                argumentos
                    .iter()
                    .try_for_each(|argumento| self.expresion(argumento, locales))
            }
            FormaExpresion::Biblioteca { funcion, .. } => Err(format!(
                "llama a {}, que no solo calcula con números",
                funcion.replacen('_', ".", 1)
            )),
            FormaExpresion::Externa { modulo, .. } => Err(format!(
                "llama al crate {modulo}, que podría no ser seguro entre hilos"
            )),
            FormaExpresion::Metodo { metodo, .. } => Err(format!(
                "usa el método '{metodo}', que trabaja con valores compartidos"
            )),
            FormaExpresion::Campo { campo, .. } => {
                Err(format!("lee el campo '{campo}' de una estructura"))
            }
            _ if !es_numero(&expresion.tipo) => Err(format!(
                "usa un valor de tipo {}, que no se puede compartir entre hilos",
                expresion.tipo.nombre()
            )),
            _ => Err("usa una expresión que no se puede repartir entre hilos".to_string()),
        }
    }

    /// Una lista que el cuerpo lee: tiene que ser de números, venir de afuera y no ser la
    /// lista que el ciclo escribe.
    fn lista_leida(&mut self, lista: &Expresion, locales: &HashSet<String>) -> Result<(), String> {
        if self.en_funcion {
            return Err("usa una lista".to_string());
        }
        if !es_lista_de_numeros(&lista.tipo) {
            return Err(format!(
                "lee un valor de tipo {}; solo se comparten listas de números",
                lista.tipo.nombre()
            ));
        }
        let Some(nombre) = nombre_de(lista) else {
            return Err("lee una lista que no está guardada en una variable".to_string());
        };
        if locales.contains(nombre) {
            return Err(format!("usa la lista '{nombre}', creada dentro del ciclo"));
        }
        if Some(nombre) == self.escrita {
            return Err(format!(
                "lee la lista '{nombre}', que el mismo ciclo escribe: una vuelta podría \
                 depender de otra"
            ));
        }
        if !self.leidas.iter().any(|l| nombre_de(l) == Some(nombre)) {
            self.leidas.push(lista.clone());
        }
        Ok(())
    }
}

/// Un ciclo según `culebra explicar`: su función, su línea, y si se reparte o por qué no.
pub type Explicacion = (String, usize, Result<(), String>);

/// Para `culebra explicar`: cada ciclo del programa, en el orden del archivo.
pub fn explicar(programa: &Programa) -> Vec<Explicacion> {
    let puras = funciones_puras(programa);
    let mut resultado = Vec::new();
    for funcion in &programa.funciones {
        recorrer(&funcion.nombre, &funcion.cuerpo, &puras, &mut resultado);
    }
    resultado.sort_by_key(|(_, linea, _)| *linea);
    resultado
}

fn recorrer(
    funcion: &str,
    sentencias: &[Sentencia],
    puras: &HashSet<String>,
    resultado: &mut Vec<Explicacion>,
) {
    for sentencia in sentencias {
        match &sentencia.forma {
            FormaSentencia::Para { cuerpo, .. } => {
                let plan = planear(sentencia, puras).map(|_| ());
                let repartido = plan.is_ok();
                resultado.push((funcion.to_string(), sentencia.linea, plan));
                // Dentro de un ciclo repartido, los ciclos anidados corren en su hilo.
                if !repartido {
                    recorrer(funcion, cuerpo, puras, resultado);
                }
            }
            FormaSentencia::ParaEn { cuerpo, .. } => {
                resultado.push((
                    funcion.to_string(),
                    sentencia.linea,
                    Err("solo se reparten ciclos sobre un rango".to_string()),
                ));
                recorrer(funcion, cuerpo, puras, resultado);
            }
            FormaSentencia::Si { ramas, sino } => {
                for (_, cuerpo) in ramas {
                    recorrer(funcion, cuerpo, puras, resultado);
                }
                if let Some(cuerpo) = sino {
                    recorrer(funcion, cuerpo, puras, resultado);
                }
            }
            FormaSentencia::Mientras { cuerpo, .. } => recorrer(funcion, cuerpo, puras, resultado),
            FormaSentencia::Coincidir { casos, .. } => {
                for (_, cuerpo) in casos {
                    recorrer(funcion, cuerpo, puras, resultado);
                }
            }
            _ => {}
        }
    }
}

/// Los nombres de las listas leídas, numerados para las rebanadas del código generado.
pub fn vistas(plan: &Plan) -> HashMap<String, usize> {
    plan.leidas
        .iter()
        .enumerate()
        .filter_map(|(k, lista)| nombre_de(lista).map(|n| (n.to_string(), k)))
        .collect()
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::{lexico, propiedad, semantico, sintactico};

    /// Lo que `culebra explicar` diría de cada ciclo: `Ok` si se reparte, o la razón.
    fn explicar_fuente(fuente: &str) -> Vec<Result<(), String>> {
        let tokens = lexico::analizar(fuente).unwrap();
        let programa = sintactico::analizar(&tokens).unwrap();
        let mut revisado = semantico::revisar(&programa).unwrap();
        propiedad::prestar_parametros(&mut revisado);
        propiedad::mover_ultimos_usos(&mut revisado);
        explicar(&revisado).into_iter().map(|(_, _, r)| r).collect()
    }

    fn razon(resultado: &Result<(), String>) -> &str {
        resultado
            .as_ref()
            .err()
            .map(String::as_str)
            .unwrap_or("se reparte")
    }

    const CUADRADO: &str = "función cuadrado(n: Entero) -> Entero:\n    regresa n * n\n\n";

    #[test]
    fn se_reparte_un_ciclo_que_escribe_su_elemento() {
        let fuente = format!(
            "{CUADRADO}función principal():\n    r = [0, 0, 0]\n    para i en rango(3):\n        r[i] = cuadrado(i)\n    imprimir(r)\n"
        );
        assert_eq!(explicar_fuente(&fuente), vec![Ok(())]);
    }

    #[test]
    fn no_se_reparte_si_una_vuelta_depende_de_la_anterior() {
        let fuente = format!(
            "{CUADRADO}función principal():\n    r = [0, 0, 0]\n    t = 0\n    para i en rango(3):\n        t = cuadrado(t)\n        r[i] = t\n    imprimir(r)\n"
        );
        let resultado = explicar_fuente(&fuente);
        assert!(
            razon(&resultado[0]).contains("viene de afuera"),
            "{resultado:?}"
        );
    }

    #[test]
    fn no_se_reparte_si_lee_la_lista_que_escribe() {
        let fuente = format!(
            "{CUADRADO}función principal():\n    r = [1, 0, 0]\n    para i en rango(1, 3):\n        r[i] = cuadrado(r[i - 1])\n    imprimir(r)\n"
        );
        let resultado = explicar_fuente(&fuente);
        assert!(
            razon(&resultado[0]).contains("que el mismo ciclo escribe"),
            "{resultado:?}"
        );
    }

    #[test]
    fn no_se_reparte_si_imprime_o_es_muy_corto_o_va_en_secuencia() {
        let fuente = format!(
            "{CUADRADO}función principal():\n    r = [0, 0]\n    para i en rango(2):\n        imprimir(i)\n        r[i] = cuadrado(i)\n    para i en rango(2):\n        r[i] = i + 1\n    para i en rango(2) en secuencia:\n        r[i] = cuadrado(i)\n"
        );
        let resultado = explicar_fuente(&fuente);
        assert!(razon(&resultado[0]).contains("imprime"), "{resultado:?}");
        assert!(
            razon(&resultado[1]).contains("muy poco trabajo"),
            "{resultado:?}"
        );
        assert!(
            razon(&resultado[2]).contains("en secuencia"),
            "{resultado:?}"
        );
    }

    #[test]
    fn una_funcion_que_imprime_o_usa_listas_no_es_pura() {
        let fuente = "función ruidosa(n: Entero) -> Entero:\n    imprimir(n)\n    regresa n\n\nfunción indirecta(n: Entero) -> Entero:\n    regresa ruidosa(n) + 1\n\nfunción callada(n: Entero) -> Entero:\n    regresa n + 1\n\nfunción principal():\n    imprimir(indirecta(1), callada(1))\n";
        let tokens = lexico::analizar(fuente).unwrap();
        let programa = semantico::revisar(&sintactico::analizar(&tokens).unwrap()).unwrap();
        let puras = funciones_puras(&programa);
        assert!(puras.contains("callada"));
        assert!(!puras.contains("ruidosa"));
        assert!(!puras.contains("indirecta"));
    }
}
