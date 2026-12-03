//! Análisis léxico: convierte el texto de un archivo `.clb` en tokens.
//!
//! La indentación es parte de la sintaxis, como en Python: al cambiar de nivel se emiten
//! tokens `Indentar` y `Desindentar`, y cada línea lógica termina en `NuevaLinea`.

use crate::error::{Error, Posicion};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tipo {
    Funcion,
    Identificador(String),
    Texto(String),
    ParenIzq,
    ParenDer,
    DosPuntos,
    Coma,
    NuevaLinea,
    Indentar,
    Desindentar,
    Fin,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub tipo: Tipo,
    pub posicion: Posicion,
}

/// Las palabras clave se aceptan con o sin acento: `función` y `funcion` son la misma.
fn palabra_clave(palabra: &str) -> Option<Tipo> {
    match palabra {
        "función" | "funcion" => Some(Tipo::Funcion),
        _ => None,
    }
}

pub fn analizar(fuente: &str) -> Result<Vec<Token>, Error> {
    let mut tokens = Vec::new();
    // Columnas de inicio de cada nivel abierto; el nivel base es 0.
    let mut niveles: Vec<usize> = vec![0];
    let mut ultima_linea = 0;

    for (indice, linea) in fuente.lines().enumerate() {
        let numero = indice + 1;
        ultima_linea = numero;
        let caracteres: Vec<char> = linea.chars().collect();

        let mut sangria = 0;
        while sangria < caracteres.len() && matches!(caracteres[sangria], ' ' | '\t') {
            if caracteres[sangria] == '\t' {
                return Err(Error::nuevo(
                    "la sangría usa un tabulador",
                    Posicion {
                        linea: numero,
                        columna: sangria + 1,
                    },
                )
                .con_ayuda("usa espacios para la sangría; se recomiendan 4 por nivel"));
            }
            sangria += 1;
        }

        // Las líneas vacías y las que solo tienen un comentario no cambian la indentación.
        if sangria == caracteres.len() || caracteres[sangria] == '#' {
            continue;
        }

        let inicio = Posicion {
            linea: numero,
            columna: sangria + 1,
        };
        let actual = *niveles.last().unwrap_or(&0);
        if sangria > actual {
            niveles.push(sangria);
            tokens.push(Token {
                tipo: Tipo::Indentar,
                posicion: inicio,
            });
        } else if sangria < actual {
            while sangria < *niveles.last().unwrap_or(&0) {
                niveles.pop();
                tokens.push(Token {
                    tipo: Tipo::Desindentar,
                    posicion: inicio,
                });
            }
            if sangria != *niveles.last().unwrap_or(&0) {
                return Err(Error::nuevo(
                    "la sangría no coincide con ningún nivel anterior",
                    inicio,
                )
                .con_ayuda("alinea esta línea con el bloque al que pertenece"));
            }
        }

        analizar_linea(&caracteres, sangria, numero, &mut tokens)?;
        let fin = Posicion {
            linea: numero,
            columna: caracteres.len() + 1,
        };
        tokens.push(Token {
            tipo: Tipo::NuevaLinea,
            posicion: fin,
        });
    }

    let final_archivo = Posicion {
        linea: ultima_linea.max(1),
        columna: 1,
    };
    while niveles.len() > 1 {
        niveles.pop();
        tokens.push(Token {
            tipo: Tipo::Desindentar,
            posicion: final_archivo,
        });
    }
    tokens.push(Token {
        tipo: Tipo::Fin,
        posicion: final_archivo,
    });
    Ok(tokens)
}

fn analizar_linea(
    caracteres: &[char],
    desde: usize,
    linea: usize,
    tokens: &mut Vec<Token>,
) -> Result<(), Error> {
    let mut i = desde;
    while i < caracteres.len() {
        let c = caracteres[i];
        let posicion = Posicion {
            linea,
            columna: i + 1,
        };
        match c {
            ' ' | '\t' => i += 1,
            '#' => break,
            '(' | ')' | ':' | ',' => {
                let tipo = match c {
                    '(' => Tipo::ParenIzq,
                    ')' => Tipo::ParenDer,
                    ':' => Tipo::DosPuntos,
                    _ => Tipo::Coma,
                };
                tokens.push(Token { tipo, posicion });
                i += 1;
            }
            '"' => {
                let (texto, siguiente) = leer_texto(caracteres, i, linea)?;
                tokens.push(Token {
                    tipo: Tipo::Texto(texto),
                    posicion,
                });
                i = siguiente;
            }
            c if c.is_alphabetic() || c == '_' => {
                let inicio = i;
                while i < caracteres.len()
                    && (caracteres[i].is_alphanumeric() || caracteres[i] == '_')
                {
                    i += 1;
                }
                let palabra: String = caracteres[inicio..i].iter().collect();
                let tipo = palabra_clave(&palabra).unwrap_or(Tipo::Identificador(palabra));
                tokens.push(Token { tipo, posicion });
            }
            otro => {
                return Err(Error::nuevo(
                    format!("no reconozco el carácter '{otro}'"),
                    posicion,
                ));
            }
        }
    }
    Ok(())
}

/// Lee un texto entre comillas dobles que empieza en `inicio`. Devuelve su contenido ya
/// sin escapes y el índice justo después de la comilla de cierre.
fn leer_texto(caracteres: &[char], inicio: usize, linea: usize) -> Result<(String, usize), Error> {
    let mut texto = String::new();
    let mut i = inicio + 1;
    while i < caracteres.len() {
        match caracteres[i] {
            '"' => return Ok((texto, i + 1)),
            '\\' => {
                let escape = caracteres.get(i + 1).copied();
                let reemplazo = match escape {
                    Some('n') => '\n',
                    Some('t') => '\t',
                    Some('"') => '"',
                    Some('\\') => '\\',
                    _ => {
                        return Err(Error::nuevo(
                            "secuencia de escape desconocida",
                            Posicion {
                                linea,
                                columna: i + 1,
                            },
                        )
                        .con_ayuda("las secuencias válidas son \\n, \\t, \\\" y \\\\"));
                    }
                };
                texto.push(reemplazo);
                i += 2;
            }
            c => {
                texto.push(c);
                i += 1;
            }
        }
    }
    Err(Error::nuevo(
        "el texto no se cerró",
        Posicion {
            linea,
            columna: inicio + 1,
        },
    )
    .con_ayuda("cierra el texto con comillas dobles: \""))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn tipos(fuente: &str) -> Vec<Tipo> {
        analizar(fuente)
            .unwrap()
            .into_iter()
            .map(|t| t.tipo)
            .collect()
    }

    fn id(nombre: &str) -> Tipo {
        Tipo::Identificador(nombre.to_string())
    }

    #[test]
    fn hola_mundo() {
        let fuente = "función principal():\n    imprimir(\"hola, mundo\")\n";
        assert_eq!(
            tipos(fuente),
            vec![
                Tipo::Funcion,
                id("principal"),
                Tipo::ParenIzq,
                Tipo::ParenDer,
                Tipo::DosPuntos,
                Tipo::NuevaLinea,
                Tipo::Indentar,
                id("imprimir"),
                Tipo::ParenIzq,
                Tipo::Texto("hola, mundo".to_string()),
                Tipo::ParenDer,
                Tipo::NuevaLinea,
                Tipo::Desindentar,
                Tipo::Fin,
            ]
        );
    }

    #[test]
    fn la_palabra_clave_acepta_acento_o_no() {
        assert_eq!(tipos("funcion")[0], Tipo::Funcion);
        assert_eq!(tipos("función")[0], Tipo::Funcion);
    }

    #[test]
    fn los_identificadores_aceptan_eñe_y_acentos() {
        assert_eq!(tipos("año_próximo")[0], id("año_próximo"));
    }

    #[test]
    fn ignora_comentarios_y_lineas_vacias() {
        let fuente = "# encabezado\n\nfunción f():\n\n    # nota\n    g()  # al final\n";
        assert!(
            !tipos(fuente)
                .iter()
                .any(|t| matches!(t, Tipo::Identificador(n) if n == "nota"))
        );
        assert_eq!(
            tipos(fuente)
                .iter()
                .filter(|t| **t == Tipo::Indentar)
                .count(),
            1
        );
    }

    #[test]
    fn varios_niveles_cierran_al_final() {
        let fuente = "a:\n    b:\n        c\n";
        let t = tipos(fuente);
        assert_eq!(t.iter().filter(|t| **t == Tipo::Indentar).count(), 2);
        assert_eq!(t.iter().filter(|t| **t == Tipo::Desindentar).count(), 2);
    }

    #[test]
    fn escapes_en_texto() {
        assert_eq!(
            tipos(r#""a\n\"b\"""#)[0],
            Tipo::Texto("a\n\"b\"".to_string())
        );
    }

    #[test]
    fn texto_sin_cerrar_marca_la_comilla_de_apertura() {
        let error = analizar("    imprimir(\"hola").unwrap_err();
        assert_eq!(error.mensaje, "el texto no se cerró");
        assert_eq!(
            error.posicion,
            Posicion {
                linea: 1,
                columna: 14
            }
        );
    }

    #[test]
    fn rechaza_tabuladores() {
        let error = analizar("a:\n\tb\n").unwrap_err();
        assert_eq!(error.mensaje, "la sangría usa un tabulador");
    }

    #[test]
    fn rechaza_sangria_desalineada() {
        let error = analizar("a:\n    b\n  c\n").unwrap_err();
        assert_eq!(
            error.mensaje,
            "la sangría no coincide con ningún nivel anterior"
        );
        assert_eq!(error.posicion.linea, 3);
    }
}
