//! Revisa que el programa tenga sentido antes de generar Rust: que exista `principal`,
//! que no haya funciones repetidas y que cada llamada apunte a algo que existe.
//!
//! Si esta etapa aprueba un programa y rustc lo rechaza, es un error de Culebra, no del usuario.

use std::collections::HashMap;

use crate::ast::{Expresion, Programa, Sentencia};
use crate::error::{Error, Posicion};

pub fn revisar(programa: &Programa) -> Result<(), Error> {
    let mut definidas: HashMap<&str, Posicion> = HashMap::new();
    for funcion in &programa.funciones {
        if funcion.nombre == "imprimir" {
            return Err(
                Error::nuevo("'imprimir' ya es una función de Culebra", funcion.posicion)
                    .con_ayuda("elige otro nombre para tu función"),
            );
        }
        if let Some(anterior) = definidas.insert(&funcion.nombre, funcion.posicion) {
            return Err(Error::nuevo(
                format!("la función '{}' ya existe", funcion.nombre),
                funcion.posicion,
            )
            .con_ayuda(format!(
                "la primera definición está en la línea {}",
                anterior.linea
            )));
        }
    }

    if !definidas.contains_key("principal") {
        let posicion = Posicion {
            linea: 1,
            columna: 1,
        };
        return Err(
            Error::nuevo("el programa no tiene función principal", posicion)
                .con_ayuda("el programa empieza en función principal(): agrégala"),
        );
    }

    for funcion in &programa.funciones {
        for Sentencia::Expresion(expresion) in &funcion.cuerpo {
            revisar_expresion(expresion, &definidas, true)?;
        }
    }
    Ok(())
}

fn revisar_expresion(
    expresion: &Expresion,
    definidas: &HashMap<&str, Posicion>,
    es_sentencia: bool,
) -> Result<(), Error> {
    match expresion {
        Expresion::Texto { posicion, .. } => {
            if es_sentencia {
                return Err(Error::nuevo("este texto no se usa", *posicion)
                    .con_ayuda("para mostrarlo en pantalla, escribe imprimir(\"...\")"));
            }
            Ok(())
        }
        Expresion::Llamada {
            nombre,
            argumentos,
            posicion,
        } => {
            if nombre == "imprimir" {
                return match argumentos.as_slice() {
                    [Expresion::Texto { .. }] => Ok(()),
                    [otro] => Err(Error::nuevo(
                        "imprimir solo acepta un texto por ahora",
                        otro.posicion(),
                    )),
                    _ => Err(Error::nuevo(
                        format!(
                            "imprimir recibe 1 argumento y le diste {}",
                            argumentos.len()
                        ),
                        *posicion,
                    )),
                };
            }
            if !definidas.contains_key(nombre.as_str()) {
                return Err(Error::nuevo(
                    format!("no existe la función '{nombre}'"),
                    *posicion,
                ));
            }
            if let Some(argumento) = argumentos.first() {
                return Err(Error::nuevo(
                    format!(
                        "'{nombre}' no recibe argumentos y le diste {}",
                        argumentos.len()
                    ),
                    argumento.posicion(),
                ));
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::{lexico, sintactico};

    fn revisar_fuente(fuente: &str) -> Result<(), Error> {
        revisar(&sintactico::analizar(&lexico::analizar(fuente)?)?)
    }

    #[test]
    fn programa_valido() {
        let fuente =
            "función saludar():\n    imprimir(\"hola\")\nfunción principal():\n    saludar()\n";
        assert!(revisar_fuente(fuente).is_ok());
    }

    #[test]
    fn falta_principal() {
        let error = revisar_fuente("función otra():\n    imprimir(\"x\")\n").unwrap_err();
        assert_eq!(error.mensaje, "el programa no tiene función principal");
    }

    #[test]
    fn funcion_repetida() {
        let fuente = "función principal():\n    imprimir(\"a\")\nfunción principal():\n    imprimir(\"b\")\n";
        let error = revisar_fuente(fuente).unwrap_err();
        assert_eq!(error.mensaje, "la función 'principal' ya existe");
        assert_eq!(error.posicion.linea, 3);
    }

    #[test]
    fn llamada_a_funcion_inexistente() {
        let error = revisar_fuente("función principal():\n    saludar()\n").unwrap_err();
        assert_eq!(error.mensaje, "no existe la función 'saludar'");
    }

    #[test]
    fn imprimir_sin_argumentos() {
        let error = revisar_fuente("función principal():\n    imprimir()\n").unwrap_err();
        assert_eq!(error.mensaje, "imprimir recibe 1 argumento y le diste 0");
    }

    #[test]
    fn texto_suelto() {
        let error = revisar_fuente("función principal():\n    \"hola\"\n").unwrap_err();
        assert_eq!(error.mensaje, "este texto no se usa");
    }
}
