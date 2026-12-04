//! `es::json` lee y escribe igual que el módulo json de Python: textos JSON al azar, válidos y
//! dañados, se leen y se vuelven a escribir con el programa compilado y con su traducción a
//! Python, y las dos salidas deben ser idénticas.

mod comun;

use std::env;
use std::fs;
use std::process::Command;

const PROGRAMA: &str = r#"usar es::archivo
usar es::json
usar es::sistema

función principal():
    para linea en archivo.líneas(sistema.argumentos()[0]):
        coincidir json.leer(linea):
            caso ok(valor):
                imprimir(json.escribir(valor))
            caso error(mensaje):
                imprimir(mensaje)
"#;

const PIEZAS: &[&str] = &[
    "0",
    "-0",
    "1",
    "-12",
    "3.25",
    "1e3",
    "-2.5E-3",
    "1e400",
    "01",
    "1.",
    ".5",
    "true",
    "false",
    "null",
    "NaN",
    "Infinity",
    "-Infinity",
    "\"\"",
    "\"hola\"",
    "\"Ñandú\"",
    "\"a\\\"b\"",
    "\"\\u00e9\"",
    "\"\\ud83d\\ude00\"",
    "\"\\n\\t\\/\"",
    "\"\\x\"",
    "[]",
    "{}",
    " ",
    ",",
    ":",
    "[",
    "]",
    "{",
    "}",
    "\"k\"",
    "9007199254740993",
    "123456789012345678901234567890",
];

fn json_al_azar(azar: &mut comun::Azar, profundidad: usize) -> String {
    match azar.hasta(6) {
        0 if profundidad < 4 => {
            let elementos: Vec<String> = (0..azar.hasta(4))
                .map(|_| json_al_azar(azar, profundidad + 1))
                .collect();
            format!("[{}]", elementos.join(", "))
        }
        1 if profundidad < 4 => {
            let pares: Vec<String> = (0..azar.hasta(4))
                .map(|k| format!("\"c{k}\": {}", json_al_azar(azar, profundidad + 1)))
                .collect();
            format!("{{{}}}", pares.join(","))
        }
        _ => PIEZAS[azar.hasta(PIEZAS.len())].to_string(),
    }
}

#[test]
fn json_lee_y_escribe_igual_que_python() {
    let Some(python) = comun::python() else {
        return;
    };
    let mut azar = comun::Azar::nuevo(2026);
    let mut lineas = Vec::new();
    for _ in 0..400 {
        let mut texto = json_al_azar(&mut azar, 0);
        // Una de cada cuatro, dañada: se quita o se repite un carácter.
        if azar.probabilidad(25) && !texto.is_empty() {
            let letras: Vec<char> = texto.chars().collect();
            let k = azar.hasta(letras.len());
            texto = if azar.probabilidad(50) {
                letras
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| *i != k)
                    .map(|(_, c)| c)
                    .collect()
            } else {
                letras[..=k].iter().chain(&letras[k..]).collect()
            };
        }
        lineas.push(texto);
    }

    let carpeta = env::temp_dir().join(format!("culebra-json-{}", std::process::id()));
    fs::create_dir_all(&carpeta).unwrap();
    let fuente = carpeta.join("json_azar.clb");
    let entrada = carpeta.join("entrada.txt");
    fs::write(&fuente, PROGRAMA).unwrap();
    fs::write(&entrada, lineas.join("\n")).unwrap();

    let ejecutable = carpeta.join(format!("json_azar{}", env::consts::EXE_SUFFIX));
    let culebra = env!("CARGO_BIN_EXE_culebra");
    let compilado = Command::new(culebra)
        .arg("compilar")
        .arg(&fuente)
        .arg("-o")
        .arg(&ejecutable)
        .output()
        .unwrap();
    assert!(
        compilado.status.success(),
        "{}",
        String::from_utf8_lossy(&compilado.stderr)
    );
    let traduccion = Command::new(culebra)
        .args(["traducir", "--a", "python"])
        .arg(&fuente)
        .output()
        .unwrap();
    let script = carpeta.join("json_azar.py");
    fs::write(&script, &traduccion.stdout).unwrap();

    let en_rust = Command::new(&ejecutable).arg(&entrada).output().unwrap();
    let en_python = Command::new(&python)
        .arg(&script)
        .arg(&entrada)
        .env("PYTHONIOENCODING", "utf-8")
        .output()
        .unwrap();
    let _ = fs::remove_dir_all(&carpeta);
    let rust = String::from_utf8_lossy(&en_rust.stdout).replace("\r\n", "\n");
    let python = String::from_utf8_lossy(&en_python.stdout).replace("\r\n", "\n");
    let distintas: Vec<String> = lineas
        .iter()
        .zip(rust.lines().zip(python.lines()))
        .filter(|(_, (r, p))| r != p)
        .take(5)
        .map(|(entrada, (r, p))| format!("{entrada}\n  rust:   {r}\n  python: {p}"))
        .collect();
    assert!(distintas.is_empty(), "\n{}", distintas.join("\n"));
    assert_eq!(
        rust.lines().count(),
        lineas.len(),
        "{}",
        String::from_utf8_lossy(&en_python.stderr)
    );
}
