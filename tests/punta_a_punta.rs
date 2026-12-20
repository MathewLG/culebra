//! Pruebas que pasan por toda la tubería: archivo .clb → Rust → rustc → ejecutable.

use std::path::Path;
use std::process::Command;

fn culebra() -> Command {
    Command::new(env!("CARGO_BIN_EXE_culebra"))
}

fn ejemplo(nombre: &str) -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("ejemplos")
        .join(nombre)
        .to_string_lossy()
        .into_owned()
}

#[test]
fn hola_mundo_corre_y_muestra_su_salida() {
    let salida = culebra()
        .args(["correr", &ejemplo("hola.clb")])
        .output()
        .unwrap();
    assert!(
        salida.status.success(),
        "{}",
        String::from_utf8_lossy(&salida.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&salida.stdout),
        "hola, mundo\n¡Culebra compila a Rust!\n"
    );
}

#[test]
fn compilar_crea_un_ejecutable() {
    let carpeta = std::env::temp_dir().join(format!("culebra-prueba-{}", std::process::id()));
    std::fs::create_dir_all(&carpeta).unwrap();
    let ejecutable = carpeta.join(format!("hola{}", std::env::consts::EXE_SUFFIX));

    let estado = culebra()
        .args(["compilar", &ejemplo("hola.clb"), "-o"])
        .arg(&ejecutable)
        .status()
        .unwrap();
    assert!(estado.success());

    let salida = Command::new(&ejecutable).output().unwrap();
    assert_eq!(
        String::from_utf8_lossy(&salida.stdout).lines().next(),
        Some("hola, mundo")
    );
    std::fs::remove_dir_all(&carpeta).unwrap();
}

#[test]
fn ver_rust_muestra_el_codigo_generado() {
    let salida = culebra()
        .args(["ver-rust", &ejemplo("hola.clb")])
        .output()
        .unwrap();
    let rust = String::from_utf8_lossy(&salida.stdout);
    assert!(rust.contains("fn cul_saludar() {"));
    assert!(rust.contains("// hola.clb:4"));
}

#[test]
fn los_errores_salen_en_español_con_la_linea_marcada() {
    let carpeta = std::env::temp_dir().join(format!("culebra-error-{}", std::process::id()));
    std::fs::create_dir_all(&carpeta).unwrap();
    let archivo = carpeta.join("roto.clb");
    std::fs::write(&archivo, "función principal():\n    imprimir(\"hola\n").unwrap();

    let salida = culebra().arg("correr").arg(&archivo).output().unwrap();
    assert!(!salida.status.success());
    let error = String::from_utf8_lossy(&salida.stderr);
    assert!(
        error.starts_with("error: el texto no se cerró\n"),
        "{error}"
    );
    assert!(error.contains("2 |     imprimir(\"hola"));
    assert!(error.contains("= ayuda: cierra el texto con comillas dobles"));
    std::fs::remove_dir_all(&carpeta).unwrap();
}

#[test]
fn correr_otra_vez_usa_el_ejecutable_guardado() {
    let carpeta = std::env::temp_dir().join(format!("culebra-cache-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&carpeta);
    let cache = carpeta.join("cache");
    std::fs::create_dir_all(&carpeta).unwrap();
    let programa = carpeta.join("p.clb");
    let correr = |texto: &str| {
        std::fs::write(&programa, texto).unwrap();
        let salida = culebra()
            .arg("correr")
            .arg(&programa)
            .env("CULEBRA_CACHE", &cache)
            .output()
            .unwrap();
        assert!(salida.status.success());
        String::from_utf8_lossy(&salida.stdout).into_owned()
    };
    let entradas = || std::fs::read_dir(&cache).map(|d| d.count()).unwrap_or(0);
    assert_eq!(correr("función principal():\n    imprimir(1)\n"), "1\n");
    assert_eq!(entradas(), 1);
    assert_eq!(correr("función principal():\n    imprimir(1)\n"), "1\n");
    assert_eq!(entradas(), 1);
    // Un programa distinto no reusa el ejecutable anterior.
    assert_eq!(correr("función principal():\n    imprimir(2)\n"), "2\n");
    assert_eq!(entradas(), 2);
    let _ = std::fs::remove_dir_all(&carpeta);
}
