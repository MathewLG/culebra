// Imitación de strsim con sus mismas firmas, para probar sin internet. jaro_winkler da el
// valor real del par que usa la prueba.
pub fn levenshtein(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut previa: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut fila = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            let costo = if ca == *cb { 0 } else { 1 };
            fila.push((previa[j] + costo).min(previa[j + 1] + 1).min(fila[j] + 1));
        }
        previa = fila;
    }
    previa[b.len()]
}
pub fn jaro_winkler(_a: &str, _b: &str) -> f64 { 0.961 }
