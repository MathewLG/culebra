//! Análisis léxico: convierte el texto de un archivo `.clb` en tokens.
//!
//! La indentación es parte de la sintaxis, como en Python: al cambiar de nivel se emiten
//! tokens `Indentar` y `Desindentar`, y cada línea lógica termina en `NuevaLinea`. Dentro
//! de paréntesis la línea puede continuar en la siguiente.

use crate::error::{Error, Posicion};

#[derive(Debug, Clone, PartialEq)]
pub enum Tipo {
    // Palabras clave
    Funcion,
    Regresa,
    Si,
    Sino,
    Mientras,
    Para,
    En,
    Romper,
    Continuar,
    Estructura,
    Enumeracion,
    Coincidir,
    Caso,
    Nada,
    Usar,
    Verdadero,
    Falso,
    Y,
    O,
    No,
    // Valores y nombres
    Identificador(String),
    Entero(i64),
    Decimal(f64),
    Texto(Vec<ParteTexto>),
    // Símbolos
    ParenIzq,
    ParenDer,
    CorcheteIzq,
    CorcheteDer,
    LlaveIzq,
    LlaveDer,
    FlechaDoble,
    DobleDosPuntos,
    Punto,
    Pregunta,
    DosPuntos,
    Coma,
    Flecha,
    Asignar,
    MasIgual,
    MenosIgual,
    PorIgual,
    EntreIgual,
    EntreEnteroIgual,
    ResiduoIgual,
    Mas,
    Menos,
    Por,
    Potencia,
    Entre,
    EntreEntero,
    Residuo,
    Igual,
    Distinto,
    Menor,
    MenorIgual,
    Mayor,
    MayorIgual,
    // Estructura
    NuevaLinea,
    Indentar,
    Desindentar,
    Fin,
}

/// Un texto entre comillas puede llevar expresiones entre llaves: `"hola, {nombre}"`.
/// Las expresiones se guardan como texto con su posición y el análisis sintáctico las lee.
#[derive(Debug, Clone, PartialEq)]
pub enum ParteTexto {
    Literal(String),
    Expresion { fuente: String, posicion: Posicion },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub tipo: Tipo,
    pub posicion: Posicion,
}

/// Las palabras clave se aceptan con o sin acento: `función` y `funcion` son la misma.
fn palabra_clave(palabra: &str) -> Option<Tipo> {
    Some(match palabra {
        "función" | "funcion" => Tipo::Funcion,
        "regresa" => Tipo::Regresa,
        "si" => Tipo::Si,
        "sino" => Tipo::Sino,
        "mientras" => Tipo::Mientras,
        "para" => Tipo::Para,
        "en" => Tipo::En,
        "romper" => Tipo::Romper,
        "continuar" => Tipo::Continuar,
        "estructura" => Tipo::Estructura,
        "enumeración" | "enumeracion" => Tipo::Enumeracion,
        "coincidir" => Tipo::Coincidir,
        "caso" => Tipo::Caso,
        "nada" => Tipo::Nada,
        "usar" => Tipo::Usar,
        "verdadero" => Tipo::Verdadero,
        "falso" => Tipo::Falso,
        "y" => Tipo::Y,
        "o" => Tipo::O,
        "no" => Tipo::No,
        _ => return None,
    })
}

/// Un paréntesis o corchete abierto que todavía no se cierra. Mientras haya alguno, la
/// línea lógica continúa en la siguiente.
#[derive(Debug, Clone, Copy)]
struct Abierto {
    caracter: char,
    posicion: Posicion,
}

fn sin_cerrar(abierto: &Abierto) -> Error {
    match abierto.caracter {
        '(' => Error::nuevo("este paréntesis nunca se cerró", abierto.posicion)
            .con_ayuda("agrega el ')' que le corresponde"),
        '[' => Error::nuevo("este corchete nunca se cerró", abierto.posicion)
            .con_ayuda("agrega el ']' que le corresponde"),
        _ => Error::nuevo("esta llave nunca se cerró", abierto.posicion)
            .con_ayuda("agrega la '}' que le corresponde"),
    }
}

pub fn analizar(fuente: &str) -> Result<Vec<Token>, Error> {
    let mut tokens = Vec::new();
    // Columnas de inicio de cada nivel abierto; el nivel base es 0.
    let mut niveles: Vec<usize> = vec![0];
    let mut parentesis_abiertos: Vec<Abierto> = Vec::new();
    let mut ultima_linea = 1;

    for (indice, linea) in fuente.lines().enumerate() {
        let numero = indice + 1;
        ultima_linea = numero;
        let caracteres: Vec<char> = linea.chars().collect();

        let mut sangria = 0;
        while sangria < caracteres.len() && matches!(caracteres[sangria], ' ' | '\t') {
            if caracteres[sangria] == '\t' && parentesis_abiertos.is_empty() {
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

        // Una línea que continúa dentro de paréntesis no abre ni cierra bloques.
        if parentesis_abiertos.is_empty() {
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
        }

        analizar_linea(
            &caracteres,
            sangria,
            numero,
            &mut tokens,
            &mut parentesis_abiertos,
        )?;
        if parentesis_abiertos.is_empty() {
            let fin = Posicion {
                linea: numero,
                columna: caracteres.len() + 1,
            };
            tokens.push(Token {
                tipo: Tipo::NuevaLinea,
                posicion: fin,
            });
        }
    }

    if let Some(abierto) = parentesis_abiertos.first() {
        return Err(sin_cerrar(abierto));
    }

    let final_archivo = Posicion {
        linea: ultima_linea,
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

/// Analiza una expresión escrita dentro de las llaves de un texto. `inicio` es la posición
/// de su primer carácter, para que los errores apunten al lugar correcto del archivo.
pub fn analizar_fragmento(fuente: &str, inicio: Posicion) -> Result<Vec<Token>, Error> {
    let caracteres: Vec<char> = fuente.chars().collect();
    let mut tokens = Vec::new();
    let mut parentesis = Vec::new();
    let corrimiento = inicio.columna - 1;
    analizar_linea(&caracteres, 0, inicio.linea, &mut tokens, &mut parentesis).map_err(
        |mut error| {
            error.posicion.columna += corrimiento;
            error
        },
    )?;
    if let Some(abierto) = parentesis.first() {
        let mut error = sin_cerrar(abierto);
        error.posicion.columna += corrimiento;
        return Err(error);
    }
    for token in &mut tokens {
        token.posicion.columna += corrimiento;
    }
    let fin = Posicion {
        linea: inicio.linea,
        columna: inicio.columna + caracteres.len(),
    };
    tokens.push(Token {
        tipo: Tipo::Fin,
        posicion: fin,
    });
    Ok(tokens)
}

fn analizar_linea(
    caracteres: &[char],
    desde: usize,
    linea: usize,
    tokens: &mut Vec<Token>,
    parentesis: &mut Vec<Abierto>,
) -> Result<(), Error> {
    let mut i = desde;
    while i < caracteres.len() {
        let c = caracteres[i];
        let siguiente = caracteres.get(i + 1).copied();
        let posicion = Posicion {
            linea,
            columna: i + 1,
        };
        let simbolo: Option<(Tipo, usize)> = match (c, siguiente) {
            ('-', Some('>')) => Some((Tipo::Flecha, 2)),
            ('+', Some('=')) => Some((Tipo::MasIgual, 2)),
            ('-', Some('=')) => Some((Tipo::MenosIgual, 2)),
            ('*', Some('*')) => Some((Tipo::Potencia, 2)),
            ('*', Some('=')) => Some((Tipo::PorIgual, 2)),
            ('/', Some('=')) => Some((Tipo::EntreIgual, 2)),
            ('/', Some('/')) if caracteres.get(i + 2) == Some(&'=') => {
                Some((Tipo::EntreEnteroIgual, 3))
            }
            ('/', Some('/')) => Some((Tipo::EntreEntero, 2)),
            ('%', Some('=')) => Some((Tipo::ResiduoIgual, 2)),
            ('=', Some('=')) => Some((Tipo::Igual, 2)),
            ('=', Some('>')) => Some((Tipo::FlechaDoble, 2)),
            (':', Some(':')) => Some((Tipo::DobleDosPuntos, 2)),
            ('!', Some('=')) => Some((Tipo::Distinto, 2)),
            ('<', Some('=')) => Some((Tipo::MenorIgual, 2)),
            ('>', Some('=')) => Some((Tipo::MayorIgual, 2)),
            (':', _) => Some((Tipo::DosPuntos, 1)),
            (',', _) => Some((Tipo::Coma, 1)),
            ('+', _) => Some((Tipo::Mas, 1)),
            ('-', _) => Some((Tipo::Menos, 1)),
            ('*', _) => Some((Tipo::Por, 1)),
            ('/', _) => Some((Tipo::Entre, 1)),
            ('%', _) => Some((Tipo::Residuo, 1)),
            ('=', _) => Some((Tipo::Asignar, 1)),
            ('<', _) => Some((Tipo::Menor, 1)),
            ('>', _) => Some((Tipo::Mayor, 1)),
            ('?', _) => Some((Tipo::Pregunta, 1)),
            _ => None,
        };
        if let Some((tipo, largo)) = simbolo {
            tokens.push(Token { tipo, posicion });
            i += largo;
            continue;
        }

        match c {
            ' ' | '\t' => i += 1,
            '#' => break,
            '(' | '[' | '{' => {
                parentesis.push(Abierto {
                    caracter: c,
                    posicion,
                });
                let tipo = match c {
                    '(' => Tipo::ParenIzq,
                    '[' => Tipo::CorcheteIzq,
                    _ => Tipo::LlaveIzq,
                };
                tokens.push(Token { tipo, posicion });
                i += 1;
            }
            ')' | ']' | '}' => {
                let esperado = match c {
                    ')' => '(',
                    ']' => '[',
                    _ => '{',
                };
                match parentesis.pop() {
                    None => {
                        let que = match c {
                            ')' => "ningún paréntesis",
                            ']' => "ningún corchete",
                            _ => "ninguna llave",
                        };
                        return Err(Error::nuevo(
                            format!("este '{c}' no cierra {que}"),
                            posicion,
                        ));
                    }
                    Some(abierto) if abierto.caracter != esperado => {
                        let cierre = match abierto.caracter {
                            '(' => ')',
                            '[' => ']',
                            _ => '}',
                        };
                        return Err(Error::nuevo(
                            format!(
                                "este '{c}' no corresponde al '{}' de la columna {}",
                                abierto.caracter, abierto.posicion.columna
                            ),
                            posicion,
                        )
                        .con_ayuda(format!("cierra primero con '{cierre}'")));
                    }
                    Some(_) => {}
                }
                let tipo = match c {
                    ')' => Tipo::ParenDer,
                    ']' => Tipo::CorcheteDer,
                    _ => Tipo::LlaveDer,
                };
                tokens.push(Token { tipo, posicion });
                i += 1;
            }
            '.' => {
                tokens.push(Token {
                    tipo: Tipo::Punto,
                    posicion,
                });
                i += 1;
            }
            '"' => {
                let (partes, despues) = leer_texto(caracteres, i, linea)?;
                tokens.push(Token {
                    tipo: Tipo::Texto(partes),
                    posicion,
                });
                i = despues;
            }
            c if c.is_ascii_digit() => {
                let (tipo, despues) = leer_numero(caracteres, i, linea)?;
                tokens.push(Token { tipo, posicion });
                i = despues;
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
            '!' => {
                return Err(Error::nuevo("no reconozco el carácter '!'", posicion)
                    .con_ayuda("para negar una condición usa la palabra no; para comparar, !="));
            }
            otro => {
                let error = Error::nuevo(format!("no reconozco el carácter '{otro}'"), posicion);
                return Err(match otro {
                    '&' => error.con_ayuda("para unir condiciones usa la palabra y"),
                    '|' => error.con_ayuda("para unir condiciones usa la palabra o"),
                    ';' => {
                        error.con_ayuda("en Culebra cada instrucción va en su propia línea, sin ;")
                    }
                    '\'' => {
                        Error::nuevo("los textos van entre comillas dobles, no simples", posicion)
                            .con_ayuda("por ejemplo: \"hola\"")
                    }
                    _ => error,
                });
            }
        }
    }
    Ok(())
}

/// Lee un número entero (`42`, `1_000`) o decimal (`2.5`, `1e3`). Devuelve el token y el índice
/// justo después del número.
fn leer_numero(caracteres: &[char], inicio: usize, linea: usize) -> Result<(Tipo, usize), Error> {
    let posicion = Posicion {
        linea,
        columna: inicio + 1,
    };
    let mut i = inicio;
    let mut digitos = String::new();
    let mut es_decimal = false;
    while i < caracteres.len() {
        match caracteres[i] {
            d if d.is_ascii_digit() => digitos.push(d),
            '_' => {}
            '.' if !es_decimal && caracteres.get(i + 1).is_some_and(char::is_ascii_digit) => {
                es_decimal = true;
                digitos.push('.');
            }
            _ => break,
        }
        i += 1;
    }
    // Notación científica como en Python: 1e3, 2.5E-4. Siempre da un Decimal.
    if matches!(caracteres.get(i), Some('e' | 'E')) {
        let con_signo = matches!(caracteres.get(i + 1), Some('+' | '-'));
        let primer_digito = i + 1 + usize::from(con_signo);
        if caracteres
            .get(primer_digito)
            .is_some_and(char::is_ascii_digit)
        {
            es_decimal = true;
            digitos.push('e');
            if con_signo {
                digitos.push(caracteres[i + 1]);
            }
            i = primer_digito;
            while let Some(&c) = caracteres.get(i) {
                match c {
                    d if d.is_ascii_digit() => digitos.push(d),
                    '_' => {}
                    _ => break,
                }
                i += 1;
            }
        }
    }
    if caracteres.get(i).is_some_and(|c| c.is_alphabetic()) {
        return Err(
            Error::nuevo("un número no puede llevar letras pegadas", posicion)
                .con_ayuda("si querías multiplicar, escribe el operador: 3 * x"),
        );
    }
    let tipo = if es_decimal {
        Tipo::Decimal(
            digitos
                .parse()
                .map_err(|_| Error::nuevo("este decimal no es válido", posicion))?,
        )
    } else {
        Tipo::Entero(digitos.parse().map_err(|_| {
            Error::nuevo("este número no cabe en un Entero", posicion)
                .con_ayuda("un Entero va de -9223372036854775808 a 9223372036854775807")
        })?)
    };
    Ok((tipo, i))
}

/// Lee un texto entre comillas dobles que empieza en `inicio`. Devuelve sus partes, ya sin
/// escapes, y el índice justo después de la comilla de cierre.
fn leer_texto(
    caracteres: &[char],
    inicio: usize,
    linea: usize,
) -> Result<(Vec<ParteTexto>, usize), Error> {
    let mut partes = Vec::new();
    let mut literal = String::new();
    let mut i = inicio + 1;
    while i < caracteres.len() {
        let posicion = Posicion {
            linea,
            columna: i + 1,
        };
        match (caracteres[i], caracteres.get(i + 1).copied()) {
            ('"', _) => {
                if !literal.is_empty() || partes.is_empty() {
                    partes.push(ParteTexto::Literal(literal));
                }
                return Ok((partes, i + 1));
            }
            ('{', Some('{')) => {
                literal.push('{');
                i += 2;
            }
            ('}', Some('}')) => {
                literal.push('}');
                i += 2;
            }
            ('{', _) => {
                let cierre = (i + 1..caracteres.len())
                    .find(|&j| caracteres[j] == '}' || caracteres[j] == '"')
                    .filter(|&j| caracteres[j] == '}')
                    .ok_or_else(|| {
                        Error::nuevo("esta llave nunca se cerró", posicion).con_ayuda(
                            "cierra la expresión con '}', o escribe {{ para una llave literal",
                        )
                    })?;
                let fuente: String = caracteres[i + 1..cierre].iter().collect();
                if fuente.trim().is_empty() {
                    return Err(Error::nuevo("las llaves están vacías", posicion).con_ayuda(
                        "escribe una expresión entre las llaves, por ejemplo {nombre}",
                    ));
                }
                if !literal.is_empty() {
                    partes.push(ParteTexto::Literal(std::mem::take(&mut literal)));
                }
                let inicio_expresion = Posicion {
                    linea,
                    columna: i + 2,
                };
                partes.push(ParteTexto::Expresion {
                    fuente,
                    posicion: inicio_expresion,
                });
                i = cierre + 1;
            }
            ('}', _) => {
                return Err(
                    Error::nuevo("esta llave no abre ninguna expresión", posicion)
                        .con_ayuda("para escribir una llave literal usa }}"),
                );
            }
            ('\\', escape) => {
                let reemplazo = match escape {
                    Some('n') => '\n',
                    Some('t') => '\t',
                    Some('"') => '"',
                    Some('\\') => '\\',
                    _ => {
                        return Err(Error::nuevo("secuencia de escape desconocida", posicion)
                            .con_ayuda("las secuencias válidas son \\n, \\t, \\\" y \\\\"));
                    }
                };
                literal.push(reemplazo);
                i += 2;
            }
            (c, _) => {
                literal.push(c);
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

    fn texto(valor: &str) -> Tipo {
        Tipo::Texto(vec![ParteTexto::Literal(valor.to_string())])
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
                texto("hola, mundo"),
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
    fn numeros() {
        assert_eq!(
            tipos("42 1_000 2.5 7")[..4],
            [
                Tipo::Entero(42),
                Tipo::Entero(1000),
                Tipo::Decimal(2.5),
                Tipo::Entero(7)
            ]
        );
    }

    #[test]
    fn notacion_cientifica() {
        assert_eq!(
            tipos("1e3 2.5E-4 7e+2 1_0e1_0")[..4],
            [
                Tipo::Decimal(1000.0),
                Tipo::Decimal(0.00025),
                Tipo::Decimal(700.0),
                Tipo::Decimal(1e11)
            ]
        );
        assert_eq!(
            analizar("x = 1e").unwrap_err().mensaje,
            "un número no puede llevar letras pegadas"
        );
    }

    #[test]
    fn numero_demasiado_grande() {
        let error = analizar("x = 9223372036854775808").unwrap_err();
        assert_eq!(error.mensaje, "este número no cabe en un Entero");
    }

    #[test]
    fn operadores_de_dos_caracteres() {
        assert_eq!(
            tipos("// == != <= >= -> += -= *= /= //= %=")[..12],
            [
                Tipo::EntreEntero,
                Tipo::Igual,
                Tipo::Distinto,
                Tipo::MenorIgual,
                Tipo::MayorIgual,
                Tipo::Flecha,
                Tipo::MasIgual,
                Tipo::MenosIgual,
                Tipo::PorIgual,
                Tipo::EntreIgual,
                Tipo::EntreEnteroIgual,
                Tipo::ResiduoIgual,
            ]
        );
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
        let t = tipos("a:\n    b:\n        c\n");
        assert_eq!(t.iter().filter(|t| **t == Tipo::Indentar).count(), 2);
        assert_eq!(t.iter().filter(|t| **t == Tipo::Desindentar).count(), 2);
    }

    #[test]
    fn dentro_de_parentesis_la_linea_continua() {
        let t = tipos("f(1,\n      2)\nx\n");
        assert_eq!(t.iter().filter(|t| **t == Tipo::NuevaLinea).count(), 2);
        assert!(!t.contains(&Tipo::Indentar));
    }

    #[test]
    fn parentesis_sin_cerrar() {
        let error = analizar("f(1,\n").unwrap_err();
        assert_eq!(error.mensaje, "este paréntesis nunca se cerró");
    }

    #[test]
    fn escapes_en_texto() {
        assert_eq!(tipos(r#""a\n\"b\"""#)[0], texto("a\n\"b\""));
    }

    #[test]
    fn texto_vacio() {
        assert_eq!(tipos(r#""""#)[0], texto(""));
    }

    #[test]
    fn texto_con_expresiones() {
        let Tipo::Texto(partes) = &tipos(r#""hola, {nombre}! {{literal}}""#)[0] else {
            panic!("debería ser un texto");
        };
        assert_eq!(partes[0], ParteTexto::Literal("hola, ".to_string()));
        assert_eq!(
            partes[1],
            ParteTexto::Expresion {
                fuente: "nombre".to_string(),
                posicion: Posicion {
                    linea: 1,
                    columna: 9
                }
            }
        );
        assert_eq!(partes[2], ParteTexto::Literal("! {literal}".to_string()));
    }

    #[test]
    fn llave_sin_cerrar() {
        let error = analizar(r#""hola {nombre""#).unwrap_err();
        assert_eq!(error.mensaje, "esta llave nunca se cerró");
    }

    #[test]
    fn texto_sin_cerrar_marca_la_comilla_de_apertura() {
        let error = analizar("    imprimir(\"hola)").unwrap_err();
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

    #[test]
    fn fragmento_con_posicion_corrida() {
        let tokens = analizar_fragmento(
            "a + 1",
            Posicion {
                linea: 3,
                columna: 10,
            },
        )
        .unwrap();
        assert_eq!(
            tokens[1].posicion,
            Posicion {
                linea: 3,
                columna: 12
            }
        );
    }
}
