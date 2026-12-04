//! Los programas del repositorio están en la forma canónica de `culebra formatear`. Los de
//! `tests/errores` no entran: sus mensajes esperados marcan columnas exactas.

use std::fs;

#[test]
fn los_programas_del_repositorio_estan_formateados() {
    let mut sin_formato = Vec::new();
    for carpeta in [
        "ejemplos",
        "bancos",
        "tests/programas",
        "tests/crates",
        "tests/modulos",
        "autocompilador",
    ] {
        for entrada in fs::read_dir(carpeta).unwrap() {
            let ruta = entrada.unwrap().path();
            if ruta.extension().is_none_or(|e| e != "clb") {
                continue;
            }
            let fuente = fs::read_to_string(&ruta).unwrap();
            let formateado = culebra::formateador::formatear(&culebra::normalizar(&fuente))
                .unwrap_or_else(|e| panic!("{}: {e:?}", ruta.display()));
            if formateado != fuente {
                sin_formato.push(ruta.display().to_string());
            }
        }
    }
    assert!(
        sin_formato.is_empty(),
        "corre culebra formatear en: {}",
        sin_formato.join(", ")
    );
}
