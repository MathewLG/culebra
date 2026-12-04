//! Un JSON mínimo para el servidor de lenguaje (`culebra lsp`), sin dependencias.

use std::fmt::Write;

#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Nulo,
    Booleano(bool),
    Numero(f64),
    Texto(String),
    Lista(Vec<Json>),
    Objeto(Vec<(String, Json)>),
}

impl Json {
    /// El valor de una clave de un objeto.
    pub fn campo(&self, clave: &str) -> Option<&Json> {
        match self {
            Json::Objeto(pares) => pares.iter().find(|(k, _)| k == clave).map(|(_, v)| v),
            _ => None,
        }
    }

    /// Sigue una ruta de claves: `valor.ruta(&["textDocument", "uri"])`.
    pub fn ruta(&self, claves: &[&str]) -> Option<&Json> {
        claves
            .iter()
            .try_fold(self, |valor, clave| valor.campo(clave))
    }

    pub fn texto(&self) -> Option<&str> {
        match self {
            Json::Texto(texto) => Some(texto),
            _ => None,
        }
    }

    pub fn numero(&self) -> Option<f64> {
        match self {
            Json::Numero(n) => Some(*n),
            _ => None,
        }
    }

    pub fn lista(&self) -> Option<&[Json]> {
        match self {
            Json::Lista(valores) => Some(valores),
            _ => None,
        }
    }

    pub fn objeto(pares: Vec<(&str, Json)>) -> Json {
        Json::Objeto(pares.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
    }

    pub fn escribir(&self) -> String {
        let mut salida = String::new();
        self.escribir_en(&mut salida);
        salida
    }

    fn escribir_en(&self, salida: &mut String) {
        match self {
            Json::Nulo => salida.push_str("null"),
            Json::Booleano(b) => salida.push_str(if *b { "true" } else { "false" }),
            Json::Numero(n) if n.fract() == 0.0 && n.abs() < 1e15 => {
                let _ = write!(salida, "{}", *n as i64);
            }
            Json::Numero(n) => {
                let _ = write!(salida, "{n}");
            }
            Json::Texto(texto) => escribir_texto(texto, salida),
            Json::Lista(valores) => {
                salida.push('[');
                for (i, valor) in valores.iter().enumerate() {
                    if i > 0 {
                        salida.push(',');
                    }
                    valor.escribir_en(salida);
                }
                salida.push(']');
            }
            Json::Objeto(pares) => {
                salida.push('{');
                for (i, (clave, valor)) in pares.iter().enumerate() {
                    if i > 0 {
                        salida.push(',');
                    }
                    escribir_texto(clave, salida);
                    salida.push(':');
                    valor.escribir_en(salida);
                }
                salida.push('}');
            }
        }
    }
}

fn escribir_texto(texto: &str, salida: &mut String) {
    salida.push('"');
    for c in texto.chars() {
        match c {
            '"' => salida.push_str("\\\""),
            '\\' => salida.push_str("\\\\"),
            '\n' => salida.push_str("\\n"),
            '\r' => salida.push_str("\\r"),
            '\t' => salida.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(salida, "\\u{:04x}", c as u32);
            }
            c => salida.push(c),
        }
    }
    salida.push('"');
}

/// Lee un texto JSON. `None` si no es válido.
pub fn leer(texto: &str) -> Option<Json> {
    let letras: Vec<char> = texto.chars().collect();
    let mut i = 0;
    let valor = valor(&letras, &mut i)?;
    espacios(&letras, &mut i);
    (i == letras.len()).then_some(valor)
}

fn espacios(letras: &[char], i: &mut usize) {
    while letras.get(*i).is_some_and(|c| c.is_whitespace()) {
        *i += 1;
    }
}

fn valor(letras: &[char], i: &mut usize) -> Option<Json> {
    espacios(letras, i);
    let sigue = |i: usize, palabra: &str| {
        palabra
            .chars()
            .enumerate()
            .all(|(k, c)| letras.get(i + k) == Some(&c))
    };
    match letras.get(*i)? {
        'n' if sigue(*i, "null") => {
            *i += 4;
            Some(Json::Nulo)
        }
        't' if sigue(*i, "true") => {
            *i += 4;
            Some(Json::Booleano(true))
        }
        'f' if sigue(*i, "false") => {
            *i += 5;
            Some(Json::Booleano(false))
        }
        '"' => texto(letras, i).map(Json::Texto),
        '[' => {
            *i += 1;
            let mut valores = Vec::new();
            espacios(letras, i);
            if letras.get(*i) == Some(&']') {
                *i += 1;
                return Some(Json::Lista(valores));
            }
            loop {
                valores.push(valor(letras, i)?);
                espacios(letras, i);
                match letras.get(*i)? {
                    ',' => *i += 1,
                    ']' => {
                        *i += 1;
                        return Some(Json::Lista(valores));
                    }
                    _ => return None,
                }
            }
        }
        '{' => {
            *i += 1;
            let mut pares = Vec::new();
            espacios(letras, i);
            if letras.get(*i) == Some(&'}') {
                *i += 1;
                return Some(Json::Objeto(pares));
            }
            loop {
                espacios(letras, i);
                let clave = texto(letras, i)?;
                espacios(letras, i);
                if letras.get(*i) != Some(&':') {
                    return None;
                }
                *i += 1;
                pares.push((clave, valor(letras, i)?));
                espacios(letras, i);
                match letras.get(*i)? {
                    ',' => *i += 1,
                    '}' => {
                        *i += 1;
                        return Some(Json::Objeto(pares));
                    }
                    _ => return None,
                }
            }
        }
        _ => {
            let inicio = *i;
            while letras
                .get(*i)
                .is_some_and(|c| c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | 'e' | 'E'))
            {
                *i += 1;
            }
            let numero: String = letras[inicio..*i].iter().collect();
            numero.parse().ok().map(Json::Numero)
        }
    }
}

fn texto(letras: &[char], i: &mut usize) -> Option<String> {
    if letras.get(*i) != Some(&'"') {
        return None;
    }
    *i += 1;
    let mut texto = String::new();
    loop {
        let c = *letras.get(*i)?;
        *i += 1;
        match c {
            '"' => return Some(texto),
            '\\' => {
                let escape = *letras.get(*i)?;
                *i += 1;
                match escape {
                    'n' => texto.push('\n'),
                    't' => texto.push('\t'),
                    'r' => texto.push('\r'),
                    'b' => texto.push('\u{8}'),
                    'f' => texto.push('\u{c}'),
                    'u' => {
                        let hex: String = letras.get(*i..*i + 4)?.iter().collect();
                        *i += 4;
                        let mut codigo = u32::from_str_radix(&hex, 16).ok()?;
                        if (0xD800..0xDC00).contains(&codigo) && letras.get(*i) == Some(&'\\') {
                            let hex: String = letras.get(*i + 2..*i + 6)?.iter().collect();
                            let bajo = u32::from_str_radix(&hex, 16).ok()?;
                            *i += 6;
                            codigo = 0x10000 + ((codigo - 0xD800) << 10) + (bajo - 0xDC00);
                        }
                        texto.push(char::from_u32(codigo).unwrap_or('\u{FFFD}'));
                    }
                    otro => texto.push(otro),
                }
            }
            c => texto.push(c),
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn ida_y_vuelta() {
        let texto = r#"{"jsonrpc":"2.0","id":1,"params":{"texto":"línea\n\"dos\"","lista":[true,null,-2.5]}}"#;
        let valor = leer(texto).unwrap();
        assert_eq!(
            valor.ruta(&["params", "texto"]).and_then(Json::texto),
            Some("línea\n\"dos\"")
        );
        assert_eq!(valor.campo("id").and_then(Json::numero), Some(1.0));
        assert_eq!(leer(&valor.escribir()).unwrap(), valor);
        assert!(leer("{\"a\":}").is_none());
    }
}
