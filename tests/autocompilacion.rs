//! Fase 6: Culebra se compila a sí misma.
//!
//! 1. El compilador principal compila `autocompilador/culebra.clb` (etapa 0).
//! 2. La etapa 0 compila `culebra.clb` a Rust, que rustc convierte en la etapa 1.
//! 3. La etapa 1 vuelve a compilar `culebra.clb`: el Rust debe ser idéntico al de la etapa
//!    0. Ese punto fijo es la prueba de que el compilador se compila a sí mismo.
//! 4. La etapa 1 compila los programas de prueba que caben en su subconjunto, y cada uno da
//!    la misma salida y el mismo mensaje de error que con el compilador principal (sin la
//!    línea: el autocompilador no la sabe).

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Los programas de prueba escritos solo con lo que el autocompilador entiende.
const PROGRAMAS: &[&str] = &[
    "tests/programas/actualizar_prestado.clb",
    "tests/programas/ambitos.clb",
    "tests/programas/archivo_inexistente.clb",
    "tests/programas/aritmetica.clb",
    "tests/programas/clave_inexistente.clb",
    "tests/programas/codigo_despues_de_regresa.clb",
    "tests/programas/decimal_entre_cero.clb",
    "tests/programas/decimales.clb",
    "tests/programas/desborde.clb",
    "tests/programas/desborde_multiplicacion.clb",
    "tests/programas/desborde_resta.clb",
    "tests/programas/desborde_signo.clb",
    "tests/programas/diccionario_crece_al_recorrerlo.clb",
    "tests/programas/division_entre_cero.clb",
    "tests/programas/entero_enorme.clb",
    "tests/programas/fibonacci.clb",
    "tests/programas/fizzbuzz.clb",
    "tests/programas/indice_fuera.clb",
    "tests/programas/indice_negativo_fuera.clb",
    "tests/programas/letra_fuera.clb",
    "tests/programas/paralelo_fuera_de_la_lista.clb",
    "tests/programas/primos.clb",
    "tests/programas/recorrer_y_reasignar.clb",
    "tests/programas/residuo_entre_cero.clb",
    "tests/programas/sacar_de_vacia.clb",
    "tests/programas/separador_vacio.clb",
    "tests/programas/textos.clb",
];

const APOYO: &str = "autocompilador/apoyo.rs";
const FUENTE: &str = "autocompilador/culebra.clb";

fn exitoso(salida: Output, que: &str) -> Output {
    assert!(
        salida.status.success(),
        "{que} falló:\n{}{}",
        String::from_utf8_lossy(&salida.stdout),
        String::from_utf8_lossy(&salida.stderr)
    );
    salida
}

fn rustc(fuente: &Path, ejecutable: &Path) {
    exitoso(
        Command::new("rustc")
            .args(["--edition", "2021"])
            .arg(fuente)
            .arg("-o")
            .arg(ejecutable)
            .output()
            .unwrap(),
        &format!("rustc con {}", fuente.display()),
    );
}

/// Compila `programa` con el autocompilador `compilador` y devuelve el Rust que generó.
fn autocompilar(compilador: &Path, programa: &str) -> Vec<u8> {
    exitoso(
        Command::new(compilador)
            .args([programa, APOYO])
            .output()
            .unwrap(),
        &format!("{} con {programa}", compilador.display()),
    )
    .stdout
}

fn ejecutable(carpeta: &Path, nombre: &str) -> PathBuf {
    carpeta.join(format!("{nombre}{}", env::consts::EXE_SUFFIX))
}

fn normalizar(texto: &[u8]) -> String {
    String::from_utf8_lossy(texto).replace("\r\n", "\n")
}

#[test]
fn culebra_se_compila_a_si_misma() {
    let carpeta = env::temp_dir().join(format!("culebra-autocompilacion-{}", std::process::id()));
    fs::create_dir_all(&carpeta).unwrap();

    let etapa0 = ejecutable(&carpeta, "etapa0");
    exitoso(
        Command::new(env!("CARGO_BIN_EXE_culebra"))
            .args(["compilar", FUENTE, "-o"])
            .arg(&etapa0)
            .output()
            .unwrap(),
        "el compilador principal con culebra.clb",
    );

    let rust0 = autocompilar(&etapa0, FUENTE);
    let fuente1 = carpeta.join("etapa1.rs");
    fs::write(&fuente1, &rust0).unwrap();
    let etapa1 = ejecutable(&carpeta, "etapa1");
    rustc(&fuente1, &etapa1);

    let rust1 = autocompilar(&etapa1, FUENTE);
    assert!(
        rust0 == rust1,
        "la etapa 1 generó un Rust distinto al de la etapa 0: no hay punto fijo"
    );

    let mut fallas = Vec::new();
    for (k, programa) in PROGRAMAS.iter().enumerate() {
        let fuente = carpeta.join(format!("programa{k}.rs"));
        fs::write(&fuente, autocompilar(&etapa1, programa)).unwrap();
        let binario = ejecutable(&carpeta, &format!("programa{k}"));
        rustc(&fuente, &binario);
        let salida = Command::new(&binario).output().unwrap();
        let base = programa.trim_end_matches(".clb");
        let esperada = fs::read(format!("{base}.salida"))
            .map(|s| normalizar(&s))
            .unwrap_or_default();
        // El autocompilador no dice la línea del error: se compara solo el mensaje.
        let primera = |texto: String| texto.lines().next().unwrap_or_default().to_string() + "\n";
        let error = fs::read(format!("{base}.error"))
            .ok()
            .map(|s| primera(normalizar(&s)));
        let obtenida = normalizar(&salida.stdout);
        let stderr = primera(normalizar(&salida.stderr));
        let bien = obtenida == esperada
            && match &error {
                Some(error) => !salida.status.success() && stderr == *error,
                None => salida.status.success(),
            };
        if !bien {
            fallas.push(format!(
                "{programa}:\n--- esperada\n{esperada}{}--- obtenida\n{obtenida}{stderr}",
                error.unwrap_or_default()
            ));
        }
    }
    let _ = fs::remove_dir_all(&carpeta);
    assert!(fallas.is_empty(), "\n{}", fallas.join("\n"));
}
