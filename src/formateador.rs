//! `culebra formatear`: escribe un programa en la forma canónica.
//!
//! - Sangría de 4 espacios por nivel. Dentro de paréntesis, corchetes o llaves que siguen en
//!   otra línea, un nivel más por cada uno abierto.
//! - Un espacio alrededor de los operadores binarios y después de comas y dos puntos; ninguno
//!   por dentro de paréntesis y corchetes, ni en `-x`, `a.b` o `es::archivo`.
//! - Palabras clave con acento: `función`, `enumeración`.
//! - Una línea en blanco como máximo, y siempre una antes de cada definición de nivel superior.
//! - Los comentarios y los textos se conservan tal cual.
//!
//! El formateador trabaja sobre el texto, no sobre el árbol, para conservar los comentarios y
//! los saltos de línea dentro de una expresión larga. Al final revisa que los tokens del
//! resultado sean los mismos que los del original: si no lo son, es un error de Culebra y el
//! archivo no se toca.

use crate::error::{Error, Posicion};
use crate::lexico::{self, ParteTexto, Tipo};
use crate::sintactico;

#[derive(Debug, Clone, PartialEq)]
enum Pieza {
    Palabra(String),
    Numero(String),
    Texto(String),
    Operador(String),
    Abre(char),
    Cierra(char),
    Coma,
    DosPuntos,
    Punto,
    Pregunta,
    Otro(char),
}

/// Las palabras clave tras las cuales un paréntesis o un signo menos empiezan algo nuevo.
const CLAVES: &[&str] = &[
    "función",
    "regresa",
    "si",
    "sino",
    "mientras",
    "para",
    "en",
    "estructura",
    "enumeración",
    "coincidir",
    "caso",
    "usar",
    "y",
    "o",
    "no",
];

pub fn formatear(fuente: &str) -> Result<String, Error> {
    let originales = lexico::analizar(fuente)?;
    sintactico::analizar(&originales)?;

    let mut salida: Vec<String> = Vec::new();
    // Las sangrías originales de los bloques abiertos, como las cuenta el análisis léxico.
    let mut niveles: Vec<usize> = vec![0];
    let mut profundidad: usize = 0;
    let mut nivel_sentencia = 0;
    let mut blanco_pendiente = false;
    // El nivel de la última línea de código escrita, para separar las definiciones.
    let mut nivel_anterior: Option<usize> = None;
    // Si la última línea de código termina en `:`: lo que sigue más adentro es su bloque.
    let mut abre_bloque = false;

    for linea in fuente.lines() {
        let linea = linea.trim_end();
        let sangria = linea.len() - linea.trim_start().len();
        let contenido = &linea[sangria..];
        if contenido.is_empty() {
            if profundidad == 0 {
                blanco_pendiente = true;
            }
            continue;
        }
        let (piezas, comentario) = piezas(contenido);
        let solo_comentario = piezas.is_empty();

        let nivel = if profundidad > 0 {
            nivel_sentencia
        } else if solo_comentario {
            // Un comentario va al nivel del bloque más profundo que su sangría alcanza, o al
            // del bloque que está por abrirse si va más adentro.
            if abre_bloque && sangria > *niveles.last().unwrap_or(&0) {
                niveles.len()
            } else {
                niveles.iter().filter(|n| **n <= sangria).count().max(1) - 1
            }
        } else {
            if sangria > *niveles.last().unwrap_or(&0) {
                niveles.push(sangria);
            } else {
                while niveles.len() > 1 && sangria < *niveles.last().unwrap_or(&0) {
                    niveles.pop();
                }
            }
            nivel_sentencia = niveles.len() - 1;
            nivel_sentencia
        };

        let empieza_cerrando = matches!(piezas.first(), Some(Pieza::Cierra(_)));
        let extra = if empieza_cerrando {
            profundidad.saturating_sub(1)
        } else {
            profundidad
        };

        let es_definicion = nivel == 0 && profundidad == 0 && !solo_comentario;
        if !salida.is_empty() {
            let separar_definicion = es_definicion
                && nivel_anterior.is_some_and(|anterior| anterior > 0)
                && salida
                    .last()
                    .is_some_and(|l| !l.trim_start().starts_with('#'));
            if blanco_pendiente || separar_definicion {
                salida.push(String::new());
            }
        }
        blanco_pendiente = false;

        let mut texto = " ".repeat(4 * (nivel + extra));
        texto.push_str(&unir(&piezas));
        if let Some(comentario) = comentario {
            if !solo_comentario {
                texto.push_str("  ");
            }
            texto.push_str(comentario);
        }
        salida.push(texto);

        for pieza in &piezas {
            match pieza {
                Pieza::Abre(_) => profundidad += 1,
                Pieza::Cierra(_) => profundidad = profundidad.saturating_sub(1),
                _ => {}
            }
        }
        if !solo_comentario {
            nivel_anterior = Some(nivel);
            abre_bloque = profundidad == 0 && piezas.last() == Some(&Pieza::DosPuntos);
        }
    }

    let mut resultado = salida.join("\n");
    resultado.push('\n');

    let nuevos = lexico::analizar(&resultado)?;
    if !mismos_tokens(&originales, &nuevos) {
        return Err(Error::nuevo(
            "error interno: el formato cambiaría el significado del programa; no lo toqué. \
             Esto es un error de Culebra: repórtalo con tu archivo .clb",
            Posicion {
                linea: 1,
                columna: 1,
            },
        ));
    }
    Ok(resultado)
}

/// Dos listas de tokens dicen lo mismo, sin contar posiciones.
fn mismos_tokens(a: &[lexico::Token], b: &[lexico::Token]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| match (&x.tipo, &y.tipo) {
            (Tipo::Texto(p), Tipo::Texto(q)) => {
                p.len() == q.len()
                    && p.iter().zip(q).all(|par| match par {
                        (ParteTexto::Literal(s), ParteTexto::Literal(t)) => s == t,
                        (
                            ParteTexto::Expresion { fuente: s, .. },
                            ParteTexto::Expresion { fuente: t, .. },
                        ) => s == t,
                        _ => false,
                    })
            }
            (x, y) => x == y,
        })
}

/// Parte una línea, ya sin sangría, en piezas, y separa su comentario si lo tiene.
fn piezas(linea: &str) -> (Vec<Pieza>, Option<&str>) {
    let caracteres: Vec<(usize, char)> = linea.char_indices().collect();
    let mut piezas = Vec::new();
    let mut i = 0;
    while i < caracteres.len() {
        let (inicio, c) = caracteres[i];
        let siguiente = caracteres.get(i + 1).map(|(_, c)| *c);
        let tomar = |hasta: usize| -> String {
            let fin = caracteres.get(hasta).map_or(linea.len(), |(j, _)| *j);
            linea[inicio..fin].to_string()
        };
        match c {
            ' ' | '\t' => i += 1,
            '#' => return (piezas, Some(&linea[inicio..])),
            '"' => {
                let mut j = i + 1;
                while j < caracteres.len() && caracteres[j].1 != '"' {
                    j += if caracteres[j].1 == '\\' { 2 } else { 1 };
                }
                let fin = (j + 1).min(caracteres.len());
                piezas.push(Pieza::Texto(tomar(fin)));
                i = fin;
            }
            c if c.is_ascii_digit() => {
                let mut j = i + 1;
                while j < caracteres.len() {
                    let d = caracteres[j].1;
                    let exponente_con_signo =
                        matches!(d, '+' | '-') && matches!(caracteres[j - 1].1, 'e' | 'E');
                    let decimal = d == '.'
                        && caracteres
                            .get(j + 1)
                            .is_some_and(|(_, e)| e.is_ascii_digit());
                    if d.is_ascii_alphanumeric() || d == '_' || exponente_con_signo || decimal {
                        j += 1;
                    } else {
                        break;
                    }
                }
                piezas.push(Pieza::Numero(tomar(j)));
                i = j;
            }
            c if c.is_alphabetic() || c == '_' => {
                let mut j = i + 1;
                while j < caracteres.len() {
                    let d = caracteres[j].1;
                    // Las letras con acento combinado (U+0300 a U+036F) son parte del nombre.
                    if d.is_alphanumeric() || d == '_' || ('\u{300}'..='\u{36f}').contains(&d) {
                        j += 1;
                    } else {
                        break;
                    }
                }
                let palabra = match tomar(j).as_str() {
                    "funcion" => "función".to_string(),
                    "enumeracion" => "enumeración".to_string(),
                    otra => otra.to_string(),
                };
                piezas.push(Pieza::Palabra(palabra));
                i = j;
            }
            '(' | '[' | '{' => {
                piezas.push(Pieza::Abre(c));
                i += 1;
            }
            ')' | ']' | '}' => {
                piezas.push(Pieza::Cierra(c));
                i += 1;
            }
            ',' => {
                piezas.push(Pieza::Coma);
                i += 1;
            }
            '.' => {
                piezas.push(Pieza::Punto);
                i += 1;
            }
            '?' => {
                piezas.push(Pieza::Pregunta);
                i += 1;
            }
            ':' if siguiente == Some(':') => {
                piezas.push(Pieza::Operador("::".to_string()));
                i += 2;
            }
            ':' => {
                piezas.push(Pieza::DosPuntos);
                i += 1;
            }
            '+' | '-' | '*' | '/' | '%' | '<' | '>' | '=' | '!' => {
                let tres: String = caracteres[i..].iter().take(3).map(|(_, c)| *c).collect();
                let dos: String = caracteres[i..].iter().take(2).map(|(_, c)| *c).collect();
                let operador = if tres == "//=" {
                    tres
                } else if [
                    "**", "//", "==", "!=", "<=", ">=", "->", "=>", "+=", "-=", "*=", "/=", "%=",
                    "++", "--",
                ]
                .contains(&dos.as_str())
                {
                    dos
                } else {
                    c.to_string()
                };
                i += operador.chars().count();
                piezas.push(Pieza::Operador(operador));
            }
            otro => {
                piezas.push(Pieza::Otro(otro));
                i += 1;
            }
        }
    }
    (piezas, None)
}

fn es_clave(pieza: &Pieza) -> bool {
    matches!(pieza, Pieza::Palabra(p) if CLAVES.contains(&p.as_str()))
}

/// Si después de `anterior` lo que sigue empieza una expresión: ahí un `-` es un signo, no
/// una resta.
fn empieza_expresion(anterior: Option<&Pieza>) -> bool {
    match anterior {
        None => true,
        Some(Pieza::Operador(o)) => o != "::",
        Some(Pieza::Abre(_) | Pieza::Coma | Pieza::DosPuntos) => true,
        Some(pieza) => es_clave(pieza),
    }
}

fn unir(piezas: &[Pieza]) -> String {
    let mut texto = String::new();
    // Si la pieza anterior fue un signo (`-x`), que no lleva espacio después.
    let mut signo = false;
    for (k, pieza) in piezas.iter().enumerate() {
        let anterior = k.checked_sub(1).map(|j| &piezas[j]);
        let espacio = match (anterior, pieza) {
            (None, _) => false,
            _ if signo => false,
            (
                _,
                Pieza::Coma | Pieza::DosPuntos | Pieza::Cierra(_) | Pieza::Pregunta | Pieza::Punto,
            ) => false,
            (Some(Pieza::Abre(_) | Pieza::Punto), _) => false,
            (Some(Pieza::Operador(o)), _) | (_, Pieza::Operador(o)) if o == "::" => false,
            (Some(Pieza::Operador(o)), _) | (_, Pieza::Operador(o)) if o == "++" || o == "--" => {
                false
            }
            (Some(anterior), Pieza::Abre('(' | '[')) => {
                !matches!(
                    anterior,
                    Pieza::Palabra(_) | Pieza::Cierra(_) | Pieza::Texto(_)
                ) || es_clave(anterior)
            }
            _ => true,
        };
        if espacio {
            texto.push(' ');
        }
        signo = matches!(pieza, Pieza::Operador(o) if o == "-" || o == "+")
            && empieza_expresion(anterior);
        match pieza {
            Pieza::Palabra(t) | Pieza::Numero(t) | Pieza::Texto(t) | Pieza::Operador(t) => {
                texto.push_str(t)
            }
            Pieza::Abre(c) | Pieza::Cierra(c) | Pieza::Otro(c) => texto.push(*c),
            Pieza::Coma => texto.push(','),
            Pieza::DosPuntos => texto.push(':'),
            Pieza::Punto => texto.push('.'),
            Pieza::Pregunta => texto.push('?'),
        }
    }
    texto
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn deja_un_programa_desordenado_en_su_forma_canonica() {
        let desordenado = "\
usar es::archivo
funcion doble( x:Entero )->Entero :
  # el doble
  regresa x*2   # sin espacios
funcion principal():


  datos=[1,2 ,3]
  si no datos[0]==-1 y longitud( datos )>0:
        imprimir(doble(-datos[ -1 ]),\"a{x}b  c\")
  p = Lista[Texto]()
  imprimir(-2 ** 2, 3 - -1)
";
        let esperado = "\
usar es::archivo
función doble(x: Entero) -> Entero:
    # el doble
    regresa x * 2  # sin espacios

función principal():

    datos = [1, 2, 3]
    si no datos[0] == -1 y longitud(datos) > 0:
        imprimir(doble(-datos[-1]), \"a{x}b  c\")
    p = Lista[Texto]()
    imprimir(-2 ** 2, 3 - -1)
";
        assert_eq!(formatear(desordenado).unwrap(), esperado);
    }

    #[test]
    fn respeta_los_saltos_dentro_de_una_expresion() {
        let fuente = "función principal():\n    numeros = [\n          1, 2,\n       3,\n    ]\n    imprimir(numeros)\n";
        let esperado = "función principal():\n    numeros = [\n        1, 2,\n        3,\n    ]\n    imprimir(numeros)\n";
        assert_eq!(formatear(fuente).unwrap(), esperado);
    }

    #[test]
    fn formatear_dos_veces_no_cambia_nada() {
        let fuente = "función principal():\n  x = {\"a\" : 1}\n  para i en rango(3) en secuencia:\n      x[\"a\"]+=i\n  imprimir(x)\n";
        let una = formatear(fuente).unwrap();
        assert_eq!(formatear(&una).unwrap(), una);
        assert!(una.contains("x = {\"a\": 1}"));
        assert!(una.contains("x[\"a\"] += i"));
    }

    #[test]
    fn no_formatea_un_programa_que_no_se_puede_leer() {
        assert!(formatear("función principal(:\n    imprimir(1)\n").is_err());
    }
}
