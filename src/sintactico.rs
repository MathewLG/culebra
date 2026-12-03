//! Análisis sintáctico: convierte los tokens en el árbol del programa.
//!
//! Gramática de la fase 0:
//!
//! ```text
//! programa  = { función }
//! función   = "función" IDENTIFICADOR "(" ")" ":" NuevaLinea Indentar { sentencia } Desindentar
//! sentencia = expresión NuevaLinea
//! expresión = TEXTO | IDENTIFICADOR "(" [ expresión { "," expresión } ] ")"
//! ```

use crate::ast::{Expresion, Funcion, Programa, Sentencia};
use crate::error::Error;
use crate::lexico::{Tipo, Token};

pub fn analizar(tokens: &[Token]) -> Result<Programa, Error> {
    let mut analizador = Analizador { tokens, actual: 0 };
    analizador.programa()
}

struct Analizador<'a> {
    tokens: &'a [Token],
    actual: usize,
}

impl Analizador<'_> {
    fn programa(&mut self) -> Result<Programa, Error> {
        let mut funciones = Vec::new();
        loop {
            match self.ver().tipo {
                Tipo::Fin => break,
                Tipo::NuevaLinea => self.avanzar(),
                Tipo::Funcion => funciones.push(self.funcion()?),
                _ => {
                    return Err(Error::nuevo(
                        format!("esperaba una función y encontré {}", describir(&self.ver().tipo)),
                        self.ver().posicion,
                    )
                    .con_ayuda("en esta versión todo el código vive dentro de funciones: función principal():"));
                }
            }
        }
        Ok(Programa { funciones })
    }

    fn funcion(&mut self) -> Result<Funcion, Error> {
        let posicion = self.ver().posicion;
        self.esperar(Tipo::Funcion, "la palabra función")?;
        let nombre = self.identificador("el nombre de la función")?;
        self.esperar(Tipo::ParenIzq, "'(' después del nombre de la función")?;
        self.esperar(Tipo::ParenDer, "')' para cerrar los parámetros")?;
        self.esperar(Tipo::DosPuntos, "':' al final de la línea de la función")?;
        self.esperar(Tipo::NuevaLinea, "un salto de línea después de ':'")?;
        if self.ver().tipo != Tipo::Indentar {
            return Err(Error::nuevo("la función no tiene cuerpo", self.ver().posicion)
                .con_ayuda("escribe el cuerpo de la función en las líneas siguientes, con 4 espacios de sangría"));
        }
        self.avanzar();

        let mut cuerpo = Vec::new();
        while !matches!(self.ver().tipo, Tipo::Desindentar | Tipo::Fin) {
            cuerpo.push(self.sentencia()?);
        }
        self.esperar(Tipo::Desindentar, "el fin del bloque")?;
        Ok(Funcion {
            nombre,
            cuerpo,
            posicion,
        })
    }

    fn sentencia(&mut self) -> Result<Sentencia, Error> {
        let expresion = self.expresion()?;
        self.esperar(Tipo::NuevaLinea, "el fin de la línea")?;
        Ok(Sentencia::Expresion(expresion))
    }

    fn expresion(&mut self) -> Result<Expresion, Error> {
        let token = self.ver().clone();
        match token.tipo {
            Tipo::Texto(valor) => {
                self.avanzar();
                Ok(Expresion::Texto {
                    valor,
                    posicion: token.posicion,
                })
            }
            Tipo::Identificador(nombre) => {
                self.avanzar();
                self.esperar(Tipo::ParenIzq, "'(' para llamar a la función")?;
                let mut argumentos = Vec::new();
                if self.ver().tipo != Tipo::ParenDer {
                    argumentos.push(self.expresion()?);
                    while self.ver().tipo == Tipo::Coma {
                        self.avanzar();
                        argumentos.push(self.expresion()?);
                    }
                }
                self.esperar(Tipo::ParenDer, "')' para cerrar la llamada")?;
                Ok(Expresion::Llamada {
                    nombre,
                    argumentos,
                    posicion: token.posicion,
                })
            }
            otro => Err(Error::nuevo(
                format!("esperaba una expresión y encontré {}", describir(&otro)),
                token.posicion,
            )),
        }
    }

    fn identificador(&mut self, que: &str) -> Result<String, Error> {
        let token = self.ver().clone();
        if let Tipo::Identificador(nombre) = token.tipo {
            self.avanzar();
            Ok(nombre)
        } else {
            Err(Error::nuevo(
                format!("esperaba {que} y encontré {}", describir(&token.tipo)),
                token.posicion,
            ))
        }
    }

    fn esperar(&mut self, tipo: Tipo, que: &str) -> Result<(), Error> {
        if self.ver().tipo == tipo {
            self.avanzar();
            Ok(())
        } else {
            Err(Error::nuevo(
                format!("esperaba {que} y encontré {}", describir(&self.ver().tipo)),
                self.ver().posicion,
            ))
        }
    }

    fn ver(&self) -> &Token {
        // El análisis léxico siempre termina con `Fin`, así que el último token existe.
        &self.tokens[self.actual.min(self.tokens.len() - 1)]
    }

    fn avanzar(&mut self) {
        if self.actual < self.tokens.len() - 1 {
            self.actual += 1;
        }
    }
}

fn describir(tipo: &Tipo) -> String {
    match tipo {
        Tipo::Funcion => "la palabra función".to_string(),
        Tipo::Identificador(nombre) => format!("el nombre '{nombre}'"),
        Tipo::Texto(_) => "un texto".to_string(),
        Tipo::ParenIzq => "'('".to_string(),
        Tipo::ParenDer => "')'".to_string(),
        Tipo::DosPuntos => "':'".to_string(),
        Tipo::Coma => "','".to_string(),
        Tipo::NuevaLinea => "el fin de la línea".to_string(),
        Tipo::Indentar => "una sangría de más".to_string(),
        Tipo::Desindentar => "el fin del bloque".to_string(),
        Tipo::Fin => "el fin del archivo".to_string(),
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::lexico;

    fn programa(fuente: &str) -> Result<Programa, Error> {
        analizar(&lexico::analizar(fuente)?)
    }

    #[test]
    fn hola_mundo() {
        let p = programa("función principal():\n    imprimir(\"hola\")\n").unwrap();
        assert_eq!(p.funciones.len(), 1);
        assert_eq!(p.funciones[0].nombre, "principal");
        let Sentencia::Expresion(Expresion::Llamada {
            nombre, argumentos, ..
        }) = &p.funciones[0].cuerpo[0]
        else {
            panic!("la sentencia debería ser una llamada");
        };
        assert_eq!(nombre, "imprimir");
        assert!(matches!(&argumentos[0], Expresion::Texto { valor, .. } if valor == "hola"));
    }

    #[test]
    fn varias_funciones_y_llamadas_sin_argumentos() {
        let fuente =
            "función saludar():\n    imprimir(\"hola\")\n\nfunción principal():\n    saludar()\n";
        let p = programa(fuente).unwrap();
        assert_eq!(p.funciones.len(), 2);
    }

    #[test]
    fn codigo_fuera_de_una_funcion() {
        let error = programa("imprimir(\"hola\")\n").unwrap_err();
        assert_eq!(
            error.mensaje,
            "esperaba una función y encontré el nombre 'imprimir'"
        );
    }

    #[test]
    fn falta_dos_puntos() {
        let error = programa("función principal()\n    imprimir(\"hola\")\n").unwrap_err();
        assert_eq!(
            error.mensaje,
            "esperaba ':' al final de la línea de la función y encontré el fin de la línea"
        );
    }

    #[test]
    fn funcion_sin_cuerpo() {
        let error = programa("función principal():\n").unwrap_err();
        assert_eq!(error.mensaje, "la función no tiene cuerpo");
    }

    #[test]
    fn parentesis_sin_cerrar() {
        let error = programa("función principal():\n    imprimir(\"hola\"\n").unwrap_err();
        assert_eq!(
            error.mensaje,
            "esperaba ')' para cerrar la llamada y encontré el fin de la línea"
        );
    }
}
