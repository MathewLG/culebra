//! Ayudas para los errores: qué nombre parecido quiso escribir el usuario, y cómo se dice
//! en Culebra lo que escribió con la costumbre de Python.

/// El candidato más parecido a `nombre`, si se parece lo suficiente para sugerirlo. No
/// distingue acentos ni mayúsculas, porque son las diferencias más comunes al escribir.
pub fn parecido<'a>(
    nombre: &str,
    candidatos: impl IntoIterator<Item = &'a str>,
) -> Option<&'a str> {
    let buscado = normal(nombre);
    // Con nombres muy cortos casi todo está a una edición; solo se sugieren diferencias de
    // mayúsculas o acentos.
    let limite = buscado.chars().count() / 3;
    candidatos
        .into_iter()
        .filter(|candidato| *candidato != nombre)
        .map(|candidato| (distancia(&buscado, &normal(candidato)), candidato))
        .filter(|(distancia, _)| *distancia <= limite)
        .min_by_key(|(distancia, _)| *distancia)
        .map(|(_, candidato)| candidato)
}

/// Cómo se escribe en Culebra una palabra o función de Python.
pub fn de_python(nombre: &str) -> Option<&'static str> {
    Some(match nombre {
        "print" => "imprimir",
        "len" => "longitud",
        "str" => "texto",
        "int" => "entero",
        "float" => "decimal",
        "range" => "rango",
        "True" | "true" => "verdadero",
        "False" | "false" => "falso",
        "None" | "null" => "nada",
        "and" => "y",
        "or" => "o",
        "not" => "no",
        "if" => "si",
        "elif" => "sino si",
        "else" => "sino",
        "while" => "mientras",
        "for" => "para",
        "in" => "en",
        "def" => "función",
        "return" => "regresa",
        "break" => "romper",
        "continue" => "continuar",
        "class" => "estructura",
        "match" => "coincidir",
        "case" => "caso",
        "import" | "from" => "usar",
        "append" | "push" => "agregar",
        "pop" => "sacar",
        "insert" => "insertar",
        "sort" => "ordenar",
        "reverse" => "invertir",
        "clear" => "limpiar",
        "copy" => "copiar",
        "index" => "posicion",
        "count" => "contar",
        "lower" => "minúsculas",
        "upper" => "mayúsculas",
        "strip" => "recortar",
        "split" => "separar",
        "replace" => "reemplazar",
        "join" => "unir",
        "startswith" => "empieza_con",
        "endswith" => "termina_con",
        "find" => "buscar",
        "get" => "obtener",
        "keys" => "claves",
        "values" => "valores",
        "items" => "para clave, valor en diccionario",
        _ => return None,
    })
}

/// Los tipos de Python y su nombre en Culebra.
pub fn tipo_de_python(nombre: &str) -> Option<&'static str> {
    Some(match nombre {
        "int" => "Entero",
        "float" => "Decimal",
        "str" => "Texto",
        "bool" => "Booleano",
        "list" => "Lista[...]",
        "dict" => "Diccionario[...]",
        "Optional" => "Opción[...]",
        _ => return None,
    })
}

fn normal(nombre: &str) -> String {
    nombre
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' => 'a',
            'é' => 'e',
            'í' => 'i',
            'ó' => 'o',
            'ú' | 'ü' => 'u',
            otro => otro,
        })
        .collect()
}

/// Distancia de edición con transposiciones (Damerau-Levenshtein restringida): `pirmero`
/// está a una sola edición de `primero`.
fn distancia(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut filas = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for (i, fila) in filas.iter_mut().enumerate() {
        fila[0] = i;
    }
    for (j, celda) in filas[0].iter_mut().enumerate() {
        *celda = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let costo = usize::from(a[i - 1] != b[j - 1]);
            let mut mejor = (filas[i - 1][j] + 1)
                .min(filas[i][j - 1] + 1)
                .min(filas[i - 1][j - 1] + costo);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                mejor = mejor.min(filas[i - 2][j - 2] + 1);
            }
            filas[i][j] = mejor;
        }
    }
    filas[a.len()][b.len()]
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn sugiere_el_nombre_mas_parecido() {
        assert_eq!(parecido("totla", ["total", "contador"]), Some("total"));
        assert_eq!(parecido("imprmir", ["imprimir", "texto"]), Some("imprimir"));
        assert_eq!(parecido("funcion", ["función"]), Some("función"));
    }

    #[test]
    fn no_sugiere_nombres_muy_distintos() {
        assert_eq!(parecido("x", ["total"]), None);
        assert_eq!(parecido("contador", ["suma", "lista"]), None);
    }

    #[test]
    fn traduce_las_costumbres_de_python() {
        assert_eq!(de_python("print"), Some("imprimir"));
        assert_eq!(de_python("True"), Some("verdadero"));
        assert_eq!(de_python("append"), Some("agregar"));
        assert_eq!(de_python("total"), None);
    }
}
