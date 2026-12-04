//! Fuzzing sin dependencias: toma los programas de prueba, los daña al azar (borra, inserta,
//! duplica, corta) y revisa dos promesas:
//!
//! 1. El compilador nunca truena: ante cualquier texto responde con un programa o con un
//!    error en español, jamás con un pánico de Rust.
//! 2. Si acepta un programa dañado, el Rust que genera compila.
//!
//! `CULEBRA_ITERACIONES` cambia cuántas mutaciones se prueban; `CULEBRA_SEMILLA` repite una.

mod comun;

use std::collections::HashSet;
use std::panic::{self, AssertUnwindSafe};
use std::path::Path;
use std::{env, fs};

use comun::Azar;

/// Fragmentos que vale la pena insertar: piezas de sintaxis que rompen las suposiciones
/// del analizador en lugares interesantes.
const FRAGMENTOS: &[&str] = &[
    "(",
    ")",
    ":",
    ",",
    "\n",
    "    ",
    "\t",
    "\"",
    "{",
    "}",
    "{{",
    "}}",
    "#",
    "\\",
    "\r\n",
    "si ",
    "sino",
    "sino si ",
    "mientras ",
    "para ",
    " en ",
    "rango(",
    "regresa",
    "romper",
    "continuar",
    "función ",
    "funcion ",
    "->",
    "=",
    "==",
    "!=",
    "+=",
    "/=",
    "-",
    "+",
    "*",
    "/",
    "//",
    "%",
    "<",
    ">=",
    "y",
    " o ",
    "no ",
    "verdadero",
    "falso",
    "0",
    "1",
    "9223372036854775807",
    "3.5",
    "1_000",
    "Entero",
    "Texto",
    "Decimal",
    "Booleano",
    "x",
    "imprimir(",
    "texto(",
    "entero(",
    "longitud(",
    "ñ",
    "é",
    "\u{301}",
    "\u{303}",
    "😀",
    "!",
    "@",
];

fn corpus() -> Vec<String> {
    let raiz = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut programas = Vec::new();
    for carpeta in ["tests/programas", "tests/errores", "ejemplos"] {
        let Ok(entradas) = fs::read_dir(raiz.join(carpeta)) else {
            continue;
        };
        let mut rutas: Vec<_> = entradas
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|ruta| ruta.extension().is_some_and(|ext| ext == "clb"))
            .collect();
        rutas.sort();
        programas.extend(
            rutas
                .iter()
                .filter_map(|ruta| fs::read_to_string(ruta).ok()),
        );
    }
    assert!(!programas.is_empty(), "no hay programas para mutar");
    programas
}

fn mutar(original: &str, azar: &mut Azar) -> String {
    let mut texto: Vec<char> = original.chars().collect();
    for _ in 0..1 + azar.hasta(4) {
        let largo = texto.len();
        let posicion = azar.hasta(largo + 1);
        match azar.hasta(6) {
            0 if largo > 0 => {
                let fin = (posicion + 1 + azar.hasta(5)).min(largo);
                texto.drain(posicion.min(largo)..fin);
            }
            1 => {
                let fragmento: Vec<char> = azar.elegir(FRAGMENTOS).chars().collect();
                texto.splice(posicion..posicion, fragmento);
            }
            2 => {
                let lineas: Vec<String> = texto
                    .iter()
                    .collect::<String>()
                    .lines()
                    .map(String::from)
                    .collect();
                if !lineas.is_empty() {
                    let mut lineas = lineas;
                    let copia = lineas[azar.hasta(lineas.len())].clone();
                    let destino = azar.hasta(lineas.len() + 1);
                    lineas.insert(destino, copia);
                    texto = lineas.join("\n").chars().collect();
                }
            }
            3 => {
                let mut lineas: Vec<String> = texto
                    .iter()
                    .collect::<String>()
                    .lines()
                    .map(String::from)
                    .collect();
                if lineas.len() > 1 {
                    let (a, b) = (azar.hasta(lineas.len()), azar.hasta(lineas.len()));
                    lineas.swap(a, b);
                    texto = lineas.join("\n").chars().collect();
                }
            }
            4 => texto.truncate(posicion),
            _ if largo > 0 => {
                let reemplazo = azar.elegir(FRAGMENTOS).chars().next().unwrap_or('x');
                texto[posicion.min(largo - 1)] = reemplazo;
            }
            _ => {}
        }
    }
    texto.into_iter().collect()
}

#[test]
fn el_compilador_nunca_truena_y_lo_que_acepta_compila() {
    let iteraciones: u64 = env::var("CULEBRA_ITERACIONES")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(3000);
    let semilla: u64 = env::var("CULEBRA_SEMILLA")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(2026);
    let programas = corpus();
    let originales: HashSet<&String> = programas.iter().collect();
    let mut azar = Azar::nuevo(semilla);
    let mut aceptados = Vec::new();
    let mut vistos = HashSet::new();

    // Los pánicos se reportan como fallas de la prueba; no hace falta verlos en la consola.
    let gancho_original = panic::take_hook();
    panic::set_hook(Box::new(|_| {}));

    let mut panicos = Vec::new();
    for iteracion in 0..iteraciones {
        let base = &programas[azar.hasta(programas.len())];
        let mutante = mutar(base, &mut azar);
        let resultado = panic::catch_unwind(AssertUnwindSafe(|| {
            // El formateador tampoco truena, y nunca cambia el significado de lo que lee.
            if let Err(error) = culebra::formateador::formatear(&culebra::normalizar(&mutante))
                && error.mensaje.starts_with("error interno")
            {
                panic!("el formateador cambió el significado del programa");
            }
            match culebra::compilar_a_rust(&mutante, "mutante.clb") {
                Ok(rust) => Some(rust),
                Err(error) => {
                    let _ = error.mostrar(&culebra::normalizar(&mutante), "mutante.clb");
                    None
                }
            }
        }));
        match resultado {
            Err(_) => {
                let ruta =
                    comun::guardar_caso(&format!("panico-{semilla}-{iteracion}.clb"), &mutante);
                panicos.push(format!(
                    "iteración {iteracion}: guardado en {}",
                    ruta.display()
                ));
            }
            Ok(Some(_)) if !originales.contains(&mutante) && vistos.insert(mutante.clone()) => {
                aceptados.push(mutante);
            }
            Ok(_) => {}
        }
    }
    panic::set_hook(gancho_original);
    assert!(
        panicos.is_empty(),
        "el compilador tronó con {} mutantes:\n{}",
        panicos.len(),
        panicos.join("\n")
    );

    // Compilar con rustc cuesta, así que solo se revisa una muestra de los aceptados.
    let mut internos = Vec::new();
    for (indice, mutante) in aceptados.iter().take(25).enumerate() {
        // Solo se compila: un mutante puede volverse un ciclo infinito al ejecutarse.
        let salida = comun::compilar_culebra(mutante, "aceptado.clb");
        let stderr = String::from_utf8_lossy(&salida.stderr);
        if !salida.status.success() {
            let ruta =
                comun::guardar_caso(&format!("rust-invalido-{semilla}-{indice}.clb"), mutante);
            internos.push(format!("{}\n{stderr}", ruta.display()));
        }
    }
    assert!(
        internos.is_empty(),
        "Culebra generó Rust inválido:\n{}",
        internos.join("\n")
    );
}
