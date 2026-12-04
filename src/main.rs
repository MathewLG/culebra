use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::{env, fs};

const AYUDA: &str = "\
Culebra: un lenguaje de programación en español que compila a Rust.

Uso:
  culebra correr <archivo.clb>                 compila y ejecuta el programa
  culebra compilar <archivo.clb> [-o <salida>]   crea un ejecutable
  culebra compilar --para python <archivo.clb>   crea un módulo que se importa desde Python
  culebra ver-rust <archivo.clb>               muestra el código Rust generado
  culebra traducir --a python <archivo.clb>    traduce el programa a Python
  culebra estadisticas <archivo.clb>           cuántos valores se mueven y cuántos se cuentan
  culebra explicar <archivo.clb>               qué ciclos se reparten entre núcleos y por qué
  culebra probar <archivo.clb>                 corre las funciones prueba_* del archivo
  culebra formatear <archivo.clb>...           escribe los archivos en la forma canónica
  culebra formatear --revisar <archivo.clb>... solo dice cuáles no están formateados
  culebra nuevo <nombre>                       crea un proyecto con culebra.toml
  culebra doctor                               revisa que estén Rust, cargo y Python
  culebra lsp                                  servidor de lenguaje para editores (lo abre la extensión)
  culebra --version                            muestra la versión
  culebra ayuda                                muestra esta ayuda

Dentro de un proyecto, correr, compilar, probar, ver-rust, explicar y estadisticas
sin archivo usan src/principal.clb.
";

/// El proyecto del archivo que se compila, si tiene `culebra.toml`.
static PROYECTO: std::sync::OnceLock<Option<culebra::proyecto::Proyecto>> =
    std::sync::OnceLock::new();

/// En un proyecto, las órdenes sin archivo usan `src/principal.clb`.
fn principal_del_proyecto() -> Result<String, String> {
    let actual = env::current_dir().map_err(|e| format!("error: {e}"))?;
    match culebra::proyecto::buscar(&actual) {
        Some(Ok(proyecto)) => Ok(proyecto.principal().display().to_string()),
        Some(Err(error)) => Err(error),
        None => Err("error: aquí no hay un culebra.toml.\nIndica un archivo, como culebra correr programa.clb, o crea un proyecto con culebra nuevo nombre".to_string()),
    }
}

fn main() -> ExitCode {
    let mut argumentos: Vec<String> = env::args().skip(1).collect();
    // `culebra correr` sin archivo, dentro de un proyecto.
    if let [orden] = argumentos.as_slice()
        && matches!(
            orden.as_str(),
            "correr" | "compilar" | "probar" | "ver-rust" | "explicar" | "estadisticas"
        )
    {
        match principal_del_proyecto() {
            Ok(principal) => argumentos.push(principal),
            Err(mensaje) => {
                eprintln!("{mensaje}");
                return ExitCode::FAILURE;
            }
        }
    }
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
        ["compilar", "--para", "python", archivo] => {
            compilar_para_python(archivo, None).map(|_| ExitCode::SUCCESS)
        }
        ["compilar", "--para", "python", archivo, "-o", salida] => {
            compilar_para_python(archivo, Some(Path::new(salida))).map(|_| ExitCode::SUCCESS)
        }
        ["compilar", "--para", otro, ..] => Err(format!(
            "no sé compilar para {otro}; por ahora solo: culebra compilar --para python <archivo.clb>"
        )),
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
        ["probar", archivo] => probar(archivo),
        ["formatear", "--revisar", archivos @ ..] if !archivos.is_empty() => {
            formatear(archivos, false)
        }
        ["formatear", archivos @ ..] if !archivos.is_empty() => formatear(archivos, true),
        ["traducir", ..] => Err(
            "por ahora Culebra solo traduce a Python: culebra traducir --a python <archivo.clb>"
                .to_string(),
        ),
        ["doctor"] => Ok(doctor()),
        ["lsp"] => culebra::lsp::servir(std::io::stdin().lock(), std::io::stdout().lock())
            .map(|codigo| ExitCode::from(codigo as u8))
            .map_err(|e| format!("error: el servidor de lenguaje se detuvo: {e}")),
        ["nuevo", nombre] => culebra::proyecto::crear(Path::new(nombre)).map(|_| {
            println!("Creé el proyecto {nombre}. Para empezar:\n\n  cd {nombre}\n  culebra correr\n  culebra probar");
            ExitCode::SUCCESS
        }),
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

/// Formatea cada archivo. Con `escribir` en falso no cambia nada: termina con error si algún
/// archivo no está formateado, para usarlo en integración continua.
fn formatear(archivos: &[&str], escribir: bool) -> Result<ExitCode, String> {
    let mut pendientes = 0;
    for archivo in archivos {
        let original = fs::read_to_string(archivo)
            .map_err(|e| format!("error: no pude leer {archivo}: {e}"))?;
        let fuente = culebra::normalizar(&original);
        let formateado = culebra::formateador::formatear(&fuente)
            .map_err(|error| error.mostrar(&fuente, archivo))?;
        if formateado == original {
            continue;
        }
        pendientes += 1;
        if escribir {
            fs::write(archivo, &formateado)
                .map_err(|e| format!("error: no pude escribir {archivo}: {e}"))?;
            println!("formateado: {archivo}");
        } else {
            println!("sin formato: {archivo}");
        }
    }
    if !escribir && pendientes > 0 {
        return Err(format!(
            "{pendientes} archivo(s) sin formato; corre culebra formatear para arreglarlos"
        ));
    }
    if pendientes == 0 {
        println!("todo estaba formateado");
    }
    Ok(ExitCode::SUCCESS)
}

/// Revisa las herramientas que Culebra usa y dice cómo conseguir las que faltan.
fn doctor() -> ExitCode {
    let version = |programa: &str| -> Option<String> {
        let salida = Command::new(programa).arg("--version").output().ok()?;
        salida.status.success().then(|| {
            String::from_utf8_lossy(&salida.stdout)
                .lines()
                .next()
                .unwrap_or_default()
                .trim()
                .to_string()
        })
    };
    println!("culebra {}", env!("CARGO_PKG_VERSION"));
    let mut falta_lo_necesario = false;
    let revisiones = [
        ("rustc", "para compilar cualquier programa", true),
        ("cargo", "para usar crates y crear módulos de Python", false),
    ];
    for (programa, para_que, necesario) in revisiones {
        match version(programa) {
            Some(version) => println!("  bien   {programa}: {version}"),
            None => {
                println!("  falta  {programa}, {para_que}");
                falta_lo_necesario |= necesario;
            }
        }
    }
    let python = ["python3", "python"].into_iter().find_map(version);
    match python {
        Some(version) => println!("  bien   {version}"),
        None => println!("  falta  Python, para traducir a Python y probar los módulos"),
    }
    match culebra::cache::carpeta() {
        Some(carpeta) => println!(
            "  caché  {} (bórrala cuando quieras; CULEBRA_SIN_CACHE=1 la apaga)",
            carpeta.display()
        ),
        None => println!("  caché  apagada"),
    }
    if falta_lo_necesario {
        println!(
            "\nInstala Rust con rustup: https://rustup.rs\nEn Windows también hacen falta las herramientas de compilación de C++ de Visual Studio."
        );
        return ExitCode::FAILURE;
    }
    println!("\nTodo listo para compilar programas de Culebra.");
    ExitCode::SUCCESS
}

/// Carga un programa con los módulos que importa. Un error ya sale listo para mostrar.
fn cargar(archivo: &str) -> Result<(culebra::Fuentes, culebra::ast::Programa), String> {
    let (fuentes, programa) = culebra::cargar(Path::new(archivo));
    let mut programa = programa.map_err(|error| fuentes.mostrar(&error))?;
    let carpeta = Path::new(archivo)
        .parent()
        .map(|c| {
            if c.as_os_str().is_empty() {
                Path::new(".")
            } else {
                c
            }
        })
        .and_then(|c| c.canonicalize().ok());
    let proyecto = match carpeta.and_then(|c| culebra::proyecto::buscar(&c)) {
        Some(Ok(proyecto)) => Some(proyecto),
        Some(Err(error)) => return Err(error),
        None => None,
    };
    // Un crate sin versión en `usar` toma la del manifiesto.
    if let Some(proyecto) = &proyecto {
        for uso in &mut programa.usos {
            if let [rust, nombre] = uso.ruta.as_slice()
                && rust == "rust"
                && uso.version.is_none()
            {
                uso.version = proyecto.crates.get(nombre).cloned();
            }
        }
    }
    let _ = PROYECTO.set(proyecto);
    Ok((fuentes, programa))
}

fn nombre_de(archivo: &str) -> String {
    Path::new(archivo)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| archivo.to_string())
}

fn explicar(archivo: &str) -> Result<ExitCode, String> {
    let (fuentes, programa) = cargar(archivo)?;
    let ciclos = culebra::explicar_paralelismo_programa(&programa)
        .map_err(|error| fuentes.mostrar(&error))?;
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
    let (fuentes, programa) = cargar(archivo)?;
    let conteo =
        culebra::estadisticas_programa(&programa).map_err(|error| fuentes.mostrar(&error))?;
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
    let (fuentes, programa) = cargar(archivo)?;
    culebra::traducir_programa_a_python(&programa, &nombre_de(archivo))
        .map_err(|error| fuentes.mostrar(&error))
}

fn traducir(archivo: &str) -> Result<String, String> {
    Ok(compilar_fuente(archivo)?.rust)
}

fn compilar_fuente(archivo: &str) -> Result<culebra::Compilado, String> {
    let (fuentes, programa) = cargar(archivo)?;
    culebra::compilar_programa(&programa, &nombre_de(archivo))
        .map_err(|error| fuentes.mostrar(&error))
}

/// Compila el archivo y devuelve la ruta del ejecutable. Sin `salida`, el ejecutable se
/// llama como el archivo, sin extensión, en la carpeta actual.
fn compilar(archivo: &str, salida: Option<&Path>) -> Result<PathBuf, String> {
    let compilado = compilar_fuente(archivo)?;
    // En un proyecto, el ejecutable se llama como el proyecto.
    let nombre = match PROYECTO.get().and_then(Option::as_ref) {
        Some(proyecto) => proyecto.nombre.clone(),
        None => Path::new(archivo)
            .file_stem()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "programa".to_string()),
    };
    let salida = salida
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from(format!("{nombre}{}", env::consts::EXE_SUFFIX)));
    construir(compilado, nombre, salida)
}

/// `culebra probar`: compila las funciones `prueba_*` del archivo y las corre.
fn probar(archivo: &str) -> Result<ExitCode, String> {
    let (fuentes, programa) = cargar(archivo)?;
    let (compilado, pruebas) = culebra::compilar_programa_pruebas(&programa, &nombre_de(archivo))
        .map_err(|error| fuentes.mostrar(&error))?;
    if pruebas.is_empty() {
        println!("{archivo} no tiene pruebas: escribe funciones que empiecen con prueba_");
        return Ok(ExitCode::SUCCESS);
    }
    let nombre = format!(
        "pruebas-{}",
        Path::new(archivo)
            .file_stem()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    );
    let ejecutable = env::temp_dir().join(format!(
        "culebra-{}-{nombre}{}",
        std::process::id(),
        env::consts::EXE_SUFFIX
    ));
    construir(compilado, nombre, ejecutable.clone())?;
    let estado = Command::new(&ejecutable).status();
    let _ = fs::remove_file(&ejecutable);
    let estado = estado.map_err(|e| format!("error: no pude correr las pruebas: {e}"))?;
    Ok(if estado.success() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

/// Convierte el Rust generado en un ejecutable en `salida`: con rustc, o con cargo si el
/// programa usa crates.
fn construir(
    compilado: culebra::Compilado,
    nombre: String,
    salida: PathBuf,
) -> Result<PathBuf, String> {
    if !compilado.crates.is_empty() {
        return compilar_con_cargo(&compilado, &Destino::Ejecutable(nombre), salida);
    }
    let rust = compilado.rust;
    let clave = culebra::cache::clave(&rust);
    if let Some(guardado) = culebra::cache::buscar(&clave)
        && fs::copy(&guardado, &salida).is_ok()
    {
        return Ok(salida);
    }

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
    culebra::cache::guardar(&clave, &salida);
    Ok(salida)
}

/// Un módulo para Python: `modulo.so` (`modulo.pyd` en Windows), que Python importa con
/// `import modulo`.
fn compilar_para_python(archivo: &str, salida: Option<&Path>) -> Result<PathBuf, String> {
    let modulo = Path::new(archivo)
        .file_stem()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let valido = modulo
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && modulo
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !valido {
        return Err(format!(
            "error: '{modulo}' no sirve como nombre de módulo de Python.\n\
             El archivo se importa por su nombre, así que usa solo letras sin acento, números y _ \
             (por ejemplo, rapido.clb)"
        ));
    }
    let (fuentes, programa) = cargar(archivo)?;
    let (compilado, avisos) =
        culebra::compilar_programa_para_python(&programa, &nombre_de(archivo), &modulo)
            .map_err(|error| fuentes.mostrar(&error))?;
    for aviso in avisos {
        eprintln!("aviso: {aviso}");
    }
    let extension = if cfg!(windows) { "pyd" } else { "so" };
    let salida = salida
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from(format!("{modulo}.{extension}")));
    let salida = compilar_con_cargo(&compilado, &Destino::ModuloPython(modulo), salida)?;
    eprintln!(
        "listo: {} (en Python: import {})",
        salida.display(),
        Path::new(&salida)
            .file_stem()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    );
    Ok(salida)
}

enum Destino {
    Ejecutable(String),
    ModuloPython(String),
}

/// Un programa que usa crates, o un módulo para Python, se construye como un proyecto de
/// cargo, que descarga los crates. La carpeta se conserva entre compilaciones para no volver
/// a compilar las dependencias.
fn compilar_con_cargo(
    compilado: &culebra::Compilado,
    destino: &Destino,
    salida: PathBuf,
) -> Result<PathBuf, String> {
    let (carpeta, paquete) = match destino {
        Destino::Ejecutable(nombre) => (
            env::temp_dir().join(format!("culebra-cargo-{nombre}")),
            "programa_culebra".to_string(),
        ),
        Destino::ModuloPython(modulo) => (
            env::temp_dir().join(format!("culebra-python-{modulo}")),
            modulo.clone(),
        ),
    };
    let fuentes = carpeta.join("src");
    fs::create_dir_all(&fuentes)
        .map_err(|e| format!("error: no pude crear {}: {e}", fuentes.display()))?;
    let mut manifiesto =
        format!("[package]\nname = \"{paquete}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n");
    if let Destino::ModuloPython(modulo) = destino {
        manifiesto.push_str(&format!(
            "[lib]\nname = \"{modulo}\"\ncrate-type = [\"cdylib\"]\n\n[dependencies]\n\
             pyo3 = {{ version = \"0.22\", features = [\"extension-module\", \"abi3-py38\"] }}\n"
        ));
    } else {
        manifiesto.push_str("[dependencies]\n");
    }
    for usado in &compilado.crates {
        manifiesto.push_str(&format!("{} = \"{}\"\n", usado.nombre, usado.version));
    }
    let escribir = |ruta: PathBuf, contenido: &str| {
        // Solo se escribe si cambió, para que cargo no recompile de más.
        if fs::read_to_string(&ruta).ok().as_deref() != Some(contenido) {
            fs::write(&ruta, contenido)
                .map_err(|e| format!("error: no pude escribir {}: {e}", ruta.display()))?;
        }
        Ok::<(), String>(())
    };
    escribir(carpeta.join("Cargo.toml"), &manifiesto)?;
    let principal = match destino {
        Destino::Ejecutable(_) => "main.rs",
        Destino::ModuloPython(_) => {
            // En macOS, los símbolos de Python los resuelve el intérprete al importar.
            fs::create_dir_all(carpeta.join(".cargo"))
                .map_err(|e| format!("error: no pude crear {}: {e}", carpeta.display()))?;
            escribir(
                carpeta.join(".cargo").join("config.toml"),
                "[target.x86_64-apple-darwin]\nrustflags = [\"-C\", \"link-arg=-undefined\", \"-C\", \"link-arg=dynamic_lookup\"]\n\n\
                 [target.aarch64-apple-darwin]\nrustflags = [\"-C\", \"link-arg=-undefined\", \"-C\", \"link-arg=dynamic_lookup\"]\n",
            )?;
            "lib.rs"
        }
    };
    escribir(fuentes.join(principal), &compilado.rust)?;
    // En un proyecto, las versiones exactas de los crates quedan en culebra.lock.
    let bloqueo = PROYECTO
        .get()
        .and_then(Option::as_ref)
        .map(|p| p.raiz.join(culebra::proyecto::BLOQUEO));
    if let Some(bloqueo) = &bloqueo
        && bloqueo.is_file()
    {
        let _ = fs::copy(bloqueo, carpeta.join("Cargo.lock"));
    }

    let resultado = Command::new("cargo")
        .args(["build", "--release", "--quiet"])
        .current_dir(&carpeta)
        // Con la ABI estable, el módulo sirve también en versiones de Python más nuevas que
        // las que PyO3 conoce.
        .env("PYO3_USE_ABI3_FORWARD_COMPATIBILITY", "1")
        .output()
        .map_err(|_| {
            "error: no encontré cargo.\nUn programa que usa crates de Rust necesita cargo: https://rustup.rs".to_string()
        })?;
    if !resultado.status.success() {
        let detalle = String::from_utf8_lossy(&resultado.stderr);
        let mut nombres: Vec<&str> = compilado.crates.iter().map(|c| c.nombre.as_str()).collect();
        if matches!(destino, Destino::ModuloPython(_)) {
            nombres.insert(0, "pyo3");
        }
        let explicacion = if detalle.contains("error[E") {
            "el código no compiló junto con los crates. Revisa que las firmas debajo de cada \
             usar rust:: coincidan con las funciones del crate: el nombre, cuántos parámetros \
             recibe y de qué tipo"
                .to_string()
        } else {
            format!(
                "cargo no pudo conseguir los crates ({}). Revisa el nombre, la versión y tu \
                 conexión a internet",
                nombres.join(", ")
            )
        };
        return Err(format!("error: {explicacion}.\n\n{detalle}"));
    }
    if let Some(bloqueo) = &bloqueo {
        let _ = fs::copy(carpeta.join("Cargo.lock"), bloqueo);
    }
    let construido = carpeta.join("target").join("release").join(match destino {
        Destino::Ejecutable(_) => format!("programa_culebra{}", env::consts::EXE_SUFFIX),
        Destino::ModuloPython(modulo) => format!(
            "{}{modulo}{}",
            env::consts::DLL_PREFIX,
            env::consts::DLL_SUFFIX
        ),
    });
    fs::copy(&construido, &salida).map_err(|e| {
        format!(
            "error: no pude copiar el ejecutable a {}: {e}",
            salida.display()
        )
    })?;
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
