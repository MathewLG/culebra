//! Módulos de Culebra que se importan desde Python (`tests/modulos`).
//!
//! Construir un módulo necesita descargar PyO3, así que la prueba solo corre con
//! `CULEBRA_MODULOS_PYTHON=1`, como en CI. Cada `usar_X.py` importa el módulo `X.clb` y su
//! salida debe coincidir con `usar_X.salida`.

use std::env;
use std::fs;
use std::process::Command;

#[test]
fn los_modulos_se_importan_desde_python() {
    if env::var("CULEBRA_MODULOS_PYTHON").is_err() {
        eprintln!("sin CULEBRA_MODULOS_PYTHON=1 no se descarga PyO3; se omite esta prueba");
        return;
    }
    let carpeta = env::temp_dir().join(format!("culebra-modulos-{}", std::process::id()));
    fs::create_dir_all(&carpeta).unwrap();
    let mut probados = 0;
    for entrada in fs::read_dir("tests/modulos").unwrap() {
        let ruta = entrada.unwrap().path();
        if ruta.extension().is_none_or(|e| e != "clb") {
            continue;
        }
        let modulo = ruta.file_stem().unwrap().to_string_lossy().into_owned();
        let extension = if cfg!(windows) { "pyd" } else { "so" };
        let salida = Command::new(env!("CARGO_BIN_EXE_culebra"))
            .args(["compilar", "--para", "python"])
            .arg(&ruta)
            .arg("-o")
            .arg(carpeta.join(format!("{modulo}.{extension}")))
            .output()
            .unwrap();
        assert!(
            salida.status.success(),
            "{modulo} no compiló:\n{}",
            String::from_utf8_lossy(&salida.stderr)
        );
        let python = if cfg!(windows) { "python" } else { "python3" };
        let usar = format!("tests/modulos/usar_{modulo}.py");
        let corrida = Command::new(python)
            .arg(&usar)
            .arg(&carpeta)
            .env("PYTHONIOENCODING", "utf-8")
            .output()
            .unwrap();
        assert!(
            corrida.status.success(),
            "{usar} falló:\n{}",
            String::from_utf8_lossy(&corrida.stderr)
        );
        let esperado = fs::read_to_string(format!("tests/modulos/usar_{modulo}.salida")).unwrap();
        assert_eq!(
            String::from_utf8_lossy(&corrida.stdout).replace("\r\n", "\n"),
            esperado
        );
        probados += 1;
    }
    assert!(probados > 0);
    let _ = fs::remove_dir_all(&carpeta);
}
