//! Pruebas diferenciales: cada programa de `tests/programas` se traduce a Python y debe dar
//! la misma salida, los mismos errores y el mismo resultado que su archivo `.salida` (y
//! `.error`), igual que el ejecutable que genera Rust.

mod comun;

use std::fs;
use std::path::Path;
use std::time::Duration;

#[test]
fn los_programas_traducidos_a_python_dan_la_misma_salida() {
    let Some(python) = comun::python() else {
        return;
    };
    let carpeta = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/programas");
    let mut rutas: Vec<_> = fs::read_dir(&carpeta)
        .expect("no pude leer tests/programas")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|ruta| ruta.extension().is_some_and(|ext| ext == "clb"))
        .collect();
    rutas.sort();
    let mut fallas = Vec::new();
    for ruta in rutas {
        let nombre = ruta.file_name().unwrap().to_string_lossy().into_owned();
        let fuente = fs::read_to_string(&ruta).expect("no pude leer el programa");
        let leer = |extension: &str| {
            fs::read_to_string(ruta.with_extension(extension))
                .unwrap_or_default()
                .replace("\r\n", "\n")
        };
        let errores = leer("error");
        let esperado = comun::Resultado {
            salida: leer("salida"),
            exito: errores.is_empty(),
            errores,
        };
        let Some(salida) =
            comun::correr_en_python(&python, &fuente, &nombre, Duration::from_secs(120))
        else {
            fallas.push(format!("{nombre}: no terminó a tiempo"));
            continue;
        };
        let obtenido = comun::Resultado::de(&salida);
        if obtenido != esperado {
            fallas.push(format!(
                "{nombre}:\n--- esperado\n{esperado:#?}\n--- obtenido en Python\n{obtenido:#?}"
            ));
        }
    }
    assert!(fallas.is_empty(), "{}", fallas.join("\n\n"));
}
