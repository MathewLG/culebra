use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::{env, fs};

const AYUDA: &str = "\
Culebra: un lenguaje de programación en español que compila a Rust.

Uso:
  culebra correr <archivo.clb>                 compila y ejecuta el programa
  culebra compilar <archivo.clb> [-o <salida>]   crea un ejecutable
  culebra ver-rust <archivo.clb>               muestra el código Rust generado
  culebra traducir --a python <archivo.clb>    traduce el programa a Python
  culebra estadisticas <archivo.clb>           cuántos valores se mueven y cuántos se cuentan
  culebra explicar <archivo.clb>               qué ciclos se reparten entre núcleos y por qué
  culebra --version                            muestra la versión
  culebra ayuda                                muestra esta ayuda
";

fn main() -> ExitCode {
    let argumentos: Vec<String> = env::args().skip(1).collect();
    let resultado = match argumentos
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["correr", archivo] => correr(archivo),
        ["compilar", archivo] => compilar(archivo, None).map(|_| ExitCode::SUCCESS),
        ["compilar", archivo, "-o", salida] => {
            compilar(archivo, Some(Path::new(salida))).map(|_| ExitCode::SUCCESS)
        }
        ["ver-rust", archivo] => traducir(archivo).map(|rust| {
            print!("{rust}");
            ExitCode::SUCCESS
        }),
        ["traducir", "--a", "python", archivo] => a_python(archivo).map(|python| {
            print!("{python}");
            ExitCode::SUCCESS
        }),
        ["estadisticas" | "estadísticas", archivo] => estadisticas(archivo),
        ["explicar", archivo] => explicar(archivo),
        ["traducir", ..] => Err(
            "por ahora Culebra solo traduce a Python: culebra traducir --a python <archivo.clb>"
                .to_string(),
        ),
        ["--version"] | ["-V"] => {
            println!("culebra {}", env!("CARGO_PKG_VERSION"));
            Ok(ExitCode::SUCCESS)
        }
        [] | ["ayuda"] | ["--help"] | ["-h"] => {
            print!("{AYUDA}");
            Ok(ExitCode::SUCCESS)
        }
        _ => Err(format!("no entendí la orden.\n\n{AYUDA}")),
    };

    resultado.unwrap_or_else(|mensaje| {
        eprint!("{mensaje}");
        if !mensaje.ends_with('\n') {
            eprintln!();
        }
        ExitCode::FAILURE
    })
}

fn explicar(archivo: &str) -> Result<ExitCode, String> {
    let fuente =
        fs::read_to_string(archivo).map_err(|e| format!("error: no pude leer {archivo}: {e}"))?;
    let fuente = culebra::normalizar(&fuente);
    let ciclos =
        culebra::explicar_paralelismo(&fuente).map_err(|error| error.mostrar(&fuente, archivo))?;
    if ciclos.is_empty() {
        println!("El programa no tiene ciclos para.");
    }
    for (funcion, linea, resultado) in ciclos {
        match resultado {
            Ok(()) => println!("línea {linea} ({funcion}): se reparte entre los núcleos"),
            Err(razon) => println!("línea {linea} ({funcion}): va en secuencia porque {razon}"),
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn estadisticas(archivo: &str) -> Result<ExitCode, String> {
    let fuente =
        fs::read_to_string(archivo).map_err(|e| format!("error: no pude leer {archivo}: {e}"))?;
    let fuente = culebra::normalizar(&fuente);
    let conteo = culebra::estadisticas(&fuente).map_err(|error| error.mostrar(&fuente, archivo))?;
    let total = conteo.total();
    let porcentaje = |n: usize| {
        if total == 0 {
            0.0
        } else {
            100.0 * n as f64 / total as f64
        }
    };
    println!("Lecturas de valores compartidos: {total}");
    println!(
        "  se mueven:           {} ({:.1}%)",
        conteo.movidas,
        porcentaje(conteo.movidas)
    );
    println!(
        "  se prestan:          {} ({:.1}%)",
        conteo.prestadas,
        porcentaje(conteo.prestadas)
    );
    println!(
        "  se cuentan con Rc:   {} ({:.1}%)",
        conteo.contadas,
        porcentaje(conteo.contadas)
    );
    Ok(ExitCode::SUCCESS)
}

fn a_python(archivo: &str) -> Result<String, String> {
    let fuente =
        fs::read_to_string(archivo).map_err(|e| format!("error: no pude leer {archivo}: {e}"))?;
    let fuente = culebra::normalizar(&fuente);
    let nombre = Path::new(archivo)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| archivo.to_string());
    culebra::traducir_a_python(&fuente, &nombre).map_err(|error| error.mostrar(&fuente, archivo))
}

fn traducir(archivo: &str) -> Result<String, String> {
    let fuente =
        fs::read_to_string(archivo).map_err(|e| format!("error: no pude leer {archivo}: {e}"))?;
    // Los errores se muestran sobre el texto normalizado, para que la marca caiga en su columna.
    let fuente = culebra::normalizar(&fuente);
    let nombre = Path::new(archivo)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| archivo.to_string());
    culebra::compilar_a_rust(&fuente, &nombre).map_err(|error| error.mostrar(&fuente, archivo))
}

/// Compila el archivo y devuelve la ruta del ejecutable. Sin `salida`, el ejecutable se
/// llama como el archivo, sin extensión, en la carpeta actual.
fn compilar(archivo: &str, salida: Option<&Path>) -> Result<PathBuf, String> {
    let rust = traducir(archivo)?;
    let nombre = Path::new(archivo)
        .file_stem()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "programa".to_string());
    let salida = salida
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from(format!("{nombre}{}", env::consts::EXE_SUFFIX)));

    let carpeta = env::temp_dir().join(format!(
        "culebra-construccion-{}-{nombre}",
        std::process::id()
    ));
    fs::create_dir_all(&carpeta)
        .map_err(|e| format!("error: no pude crear {}: {e}", carpeta.display()))?;
    let archivo_rust = carpeta.join("main.rs");
    fs::write(&archivo_rust, &rust)
        .map_err(|e| format!("error: no pude escribir {}: {e}", archivo_rust.display()))?;

    let resultado = Command::new("rustc")
        .args([
            "--edition",
            "2021",
            "-O",
            "--crate-name",
            "programa_culebra",
        ])
        .arg(&archivo_rust)
        .arg("-o")
        .arg(&salida)
        .output();
    let _ = fs::remove_dir_all(&carpeta);

    let resultado = resultado.map_err(|_| {
        "error: no encontré rustc.\nCulebra necesita Rust instalado para compilar: https://rustup.rs".to_string()
    })?;
    if !resultado.status.success() {
        return Err(format!(
            "error interno: el código Rust que generó Culebra no compiló.\n\
             Esto es un error de Culebra, no de tu programa. Repórtalo en \
             https://github.com/MathewLG/culebra/issues con tu archivo .clb.\n\n{}",
            String::from_utf8_lossy(&resultado.stderr)
        ));
    }
    Ok(salida)
}

fn correr(archivo: &str) -> Result<ExitCode, String> {
    let nombre = Path::new(archivo)
        .file_stem()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "programa".to_string());
    let ejecutable = env::temp_dir().join(format!(
        "culebra-{}-{nombre}{}",
        std::process::id(),
        env::consts::EXE_SUFFIX
    ));
    compilar(archivo, Some(&ejecutable))?;
    let estado = Command::new(&ejecutable).status();
    let _ = fs::remove_file(&ejecutable);
    let estado = estado.map_err(|e| format!("error: no pude ejecutar el programa: {e}"))?;
    Ok(ExitCode::from(
        estado.code().unwrap_or(1).clamp(0, 255) as u8
    ))
}
