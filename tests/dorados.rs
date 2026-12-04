//! Pruebas doradas: cada archivo de `tests/programas` se compila y se ejecuta, y su salida
//! se compara con el archivo `.salida` del mismo nombre. Si existe un `.error`, el programa
//! debe fallar al ejecutarse con ese mensaje.
//!
//! Cada archivo de `tests/errores` no debe compilar, y su mensaje debe coincidir con el
//! `.error` del mismo nombre.
//!
//! Para agregar un caso basta con crear los archivos; no hay que tocar este código.

use std::fs;
use std::path::Path;
use std::process::Command;

fn culebra() -> Command {
    let mut comando = Command::new(env!("CARGO_BIN_EXE_culebra"));
    comando.current_dir(env!("CARGO_MANIFEST_DIR"));
    comando
}

/// Los `.clb` de una carpeta, como rutas relativas con `/` para que los mensajes de error
/// sean iguales en todos los sistemas.
fn programas(carpeta: &str) -> Vec<String> {
    let ruta = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join(carpeta);
    let mut nombres: Vec<String> = fs::read_dir(ruta)
        .unwrap()
        .filter_map(|entrada| {
            let nombre = entrada.ok()?.file_name().to_string_lossy().into_owned();
            nombre
                .strip_suffix(".clb")
                .map(|base| format!("tests/{carpeta}/{base}"))
        })
        .collect();
    nombres.sort();
    assert!(!nombres.is_empty(), "no hay programas en tests/{carpeta}");
    nombres
}

fn leer(ruta: &str) -> Option<String> {
    fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(ruta)).ok()
}

#[test]
fn programas_dan_la_salida_esperada() {
    // Con 4 hilos los ciclos repartidos corren en paralelo aunque la máquina tenga un núcleo.
    revisar_programas(|_| true, "4");
}

#[test]
fn los_ciclos_repartidos_dan_lo_mismo_con_cualquier_numero_de_hilos() {
    for hilos in ["1", "2", "3", "7"] {
        revisar_programas(|base| base.contains("paralelo"), hilos);
    }
}

fn revisar_programas(elegir: impl Fn(&str) -> bool, hilos: &str) {
    let mut fallas = Vec::new();
    for base in programas("programas").into_iter().filter(|b| elegir(b)) {
        let salida = culebra()
            .args(["correr", &format!("{base}.clb")])
            .env("CULEBRA_HILOS", hilos)
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&salida.stdout);
        let stderr = String::from_utf8_lossy(&salida.stderr);
        let esperada = leer(&format!("{base}.salida")).unwrap_or_default();
        if stdout != esperada {
            fallas.push(format!(
                "{base} ({hilos} hilos): salida distinta\n--- esperada\n{esperada}--- obtenida\n{stdout}{stderr}"
            ));
            continue;
        }
        match leer(&format!("{base}.error")) {
            Some(error) if salida.status.success() || stderr != error => {
                fallas.push(format!(
                    "{base}: debía fallar con\n{error}y dio ({}):\n{stderr}",
                    salida.status
                ));
            }
            None if !salida.status.success() => {
                fallas.push(format!("{base}: falló sin esperarse\n{stderr}"));
            }
            _ => {}
        }
    }
    assert!(fallas.is_empty(), "\n{}", fallas.join("\n"));
}

#[test]
fn errores_de_compilacion_dan_el_mensaje_esperado() {
    let mut fallas = Vec::new();
    for base in programas("errores") {
        let salida = culebra()
            .args(["ver-rust", &format!("{base}.clb")])
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&salida.stderr);
        let esperado = leer(&format!("{base}.error")).unwrap_or_default();
        if salida.status.success() || stderr != esperado {
            fallas.push(format!(
                "{base}:\n--- esperado\n{esperado}--- obtenido\n{stderr}"
            ));
        }
    }
    assert!(fallas.is_empty(), "\n{}", fallas.join("\n"));
}
