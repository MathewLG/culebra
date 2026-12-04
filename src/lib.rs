//! Culebra: un lenguaje de programación en español que compila a Rust.
//!
//! La tubería es: texto → [`lexico`] → [`sintactico`] → [`semantico`] (produce el [`ir`])
//! → [`generador`] → Rust. El mismo IR también se traduce a Python con [`python`].

pub mod ast;
pub mod cache;
pub mod error;
pub mod formateador;
pub mod generador;
pub mod ir;
pub mod json;
pub mod lexico;
pub mod lsp;
pub mod paralelo;
pub mod propiedad;
pub mod proyecto;
pub mod python;
pub mod semantico;
pub mod sintactico;
pub mod sugerencias;

use error::{Error, LINEAS_POR_ARCHIVO, Posicion};

/// Traduce el código de un archivo `.clb` a código Rust. `archivo` solo se usa para los
/// comentarios del código generado.
pub fn compilar_a_rust(fuente: &str, archivo: &str) -> Result<String, Error> {
    Ok(compilar(fuente, archivo)?.rust)
}

/// El resultado de compilar: el código Rust y los crates que necesita.
pub struct Compilado {
    pub rust: String,
    /// Si no está vacío, el programa se construye con cargo en lugar de rustc.
    pub crates: Vec<ir::Crate>,
}

/// Un programa de un solo archivo, ya en el árbol sintáctico.
pub fn analizar(fuente: &str) -> Result<ast::Programa, Error> {
    let fuente = normalizar(fuente);
    let tokens = lexico::analizar(&fuente)?;
    sintactico::analizar(&tokens)
}

/// Los textos de los archivos de un programa, para mostrar sus errores. El archivo `n`
/// corresponde a las líneas desde `n * LINEAS_POR_ARCHIVO`.
#[derive(Debug, Default, Clone)]
pub struct Fuentes {
    /// El nombre con que se muestra cada archivo y su texto ya normalizado.
    pub archivos: Vec<(String, String)>,
}

impl Fuentes {
    /// Un error con la línea marcada en el archivo donde ocurrió.
    pub fn mostrar(&self, error: &Error) -> String {
        let indice = error.posicion.linea / LINEAS_POR_ARCHIVO;
        let Some((archivo, fuente)) = self.archivos.get(indice) else {
            return format!("error: {}\n", error.mensaje);
        };
        let mut local = error.clone();
        local.posicion.linea -= indice * LINEAS_POR_ARCHIVO;
        local.mostrar(fuente, archivo)
    }
}

/// Carga un programa desde su archivo principal, con los archivos que importa (`importar
/// nombre` busca `nombre.clb` en la misma carpeta). Todos se juntan en un solo programa; las
/// líneas de cada archivo llevan su número (ver `LINEAS_POR_ARCHIVO`).
pub fn cargar(ruta: &std::path::Path) -> (Fuentes, Result<ast::Programa, Error>) {
    cargar_con(ruta, &|ruta| std::fs::read_to_string(ruta))
}

/// Como `cargar`, pero lee cada archivo con `leer`. El servidor de lenguaje lo usa para ver el
/// texto que el editor tiene abierto aunque no esté guardado.
pub fn cargar_con(
    ruta: &std::path::Path,
    leer: &dyn Fn(&std::path::Path) -> std::io::Result<String>,
) -> (Fuentes, Result<ast::Programa, Error>) {
    let mut fuentes = Fuentes::default();
    let mut programa = ast::Programa {
        importaciones: Vec::new(),
        modulos: Vec::new(),
        archivos: Vec::new(),
        usos: Vec::new(),
        estructuras: Vec::new(),
        enumeraciones: Vec::new(),
        funciones: Vec::new(),
        constantes: Vec::new(),
    };
    let mut en_curso = Vec::new();
    let resultado = cargar_archivo(ruta, None, leer, &mut fuentes, &mut programa, &mut en_curso);
    (fuentes, resultado.map(|_| programa))
}

fn cargar_archivo(
    ruta: &std::path::Path,
    importado_en: Option<(String, Posicion)>,
    leer: &dyn Fn(&std::path::Path) -> std::io::Result<String>,
    fuentes: &mut Fuentes,
    programa: &mut ast::Programa,
    en_curso: &mut Vec<std::path::PathBuf>,
) -> Result<(), Error> {
    let lugar = importado_en
        .as_ref()
        .map(|(_, posicion)| *posicion)
        .unwrap_or(Posicion {
            linea: 1,
            columna: 1,
        });
    let canonica = ruta.canonicalize().unwrap_or_else(|_| ruta.to_path_buf());
    if let Some(inicio) = en_curso.iter().position(|r| *r == canonica) {
        let ciclo: Vec<String> = en_curso[inicio..]
            .iter()
            .chain(std::iter::once(&canonica))
            .map(|r| {
                r.file_stem()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            })
            .collect();
        return Err(Error::nuevo(
            format!("importación circular: {}", ciclo.join(" → ")),
            lugar,
        )
        .con_ayuda(
            "dos módulos no pueden importarse entre sí; mueve lo que comparten a un tercero",
        ));
    }
    let texto = leer(ruta).map_err(|e| {
        let motivo = match e.kind() {
            std::io::ErrorKind::NotFound => "no existe".to_string(),
            _ => e.to_string(),
        };
        let mensaje = match &importado_en {
            Some((modulo, _)) => format!(
                "no pude leer el módulo {modulo} ({}): {motivo}",
                ruta.display().to_string().replace('\\', "/")
            ),
            None => format!("no pude leer {}: {motivo}", ruta.display()),
        };
        Error::nuevo(mensaje, lugar)
    })?;
    let indice = fuentes.archivos.len();
    // Con `/` también en Windows, para que el mensaje sea el mismo en todos los sistemas.
    let nombre_visible = ruta.display().to_string().replace('\\', "/");
    let texto = normalizar(&texto);
    fuentes.archivos.push((nombre_visible, texto.clone()));
    programa.archivos.push(
        ruta.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
    );
    if let Some((modulo, _)) = &importado_en {
        programa.modulos.push((modulo.clone(), indice));
    }

    let mut tokens = lexico::analizar(&texto).map_err(|e| desplazar_error(e, indice))?;
    for token in &mut tokens {
        desplazar_token(token, indice);
    }
    let archivo = sintactico::analizar(&tokens)?;
    if indice > 0
        && let Some(principal) = archivo.funciones.iter().find(|f| f.nombre == "principal")
    {
        return Err(Error::nuevo(
            "un módulo importado no puede tener función principal",
            principal.posicion,
        )
        .con_ayuda("el programa empieza en la principal del archivo que corres"));
    }

    en_curso.push(canonica);
    let carpeta = ruta
        .parent()
        .map(std::path::Path::to_path_buf)
        .unwrap_or_default();
    for (modulo, posicion) in &archivo.importaciones {
        if programa.modulos.iter().any(|(m, _)| m == modulo) {
            continue;
        }
        let ruta_modulo = carpeta.join(format!("{modulo}.clb"));
        cargar_archivo(
            &ruta_modulo,
            Some((modulo.clone(), *posicion)),
            leer,
            fuentes,
            programa,
            en_curso,
        )?;
    }
    en_curso.pop();

    for uso in archivo.usos {
        if !programa.usos.iter().any(|u| u.ruta == uso.ruta) {
            programa.usos.push(uso);
        }
    }
    programa.importaciones.extend(archivo.importaciones);
    programa.estructuras.extend(archivo.estructuras);
    programa.enumeraciones.extend(archivo.enumeraciones);
    programa.funciones.extend(archivo.funciones);
    programa.constantes.extend(archivo.constantes);
    Ok(())
}

fn desplazar_error(mut error: Error, indice: usize) -> Error {
    error.posicion.linea += indice * LINEAS_POR_ARCHIVO;
    error
}

fn desplazar_token(token: &mut lexico::Token, indice: usize) {
    let desplazamiento = indice * LINEAS_POR_ARCHIVO;
    token.posicion.linea += desplazamiento;
    if let lexico::Tipo::Texto(partes) = &mut token.tipo {
        for parte in partes {
            if let lexico::ParteTexto::Expresion { posicion, .. } = parte {
                posicion.linea += desplazamiento;
            }
        }
    }
}

/// Revisa los tipos y nombres de un programa sin generar código; no exige `principal`, para
/// poder revisar un módulo solo.
pub fn revisar_programa(programa: &ast::Programa) -> Result<(), Error> {
    semantico::revisar_modulo(programa).map(|_| ())
}

fn revisado(programa: &ast::Programa, exige_principal: bool) -> Result<ir::Programa, Error> {
    let mut revisado = if exige_principal {
        semantico::revisar(programa)?
    } else {
        semantico::revisar_modulo(programa)?
    };
    propiedad::prestar_parametros(&mut revisado);
    propiedad::mover_ultimos_usos(&mut revisado);
    Ok(revisado)
}

/// Compila un archivo como extensión de Python: el Rust usa PyO3, y los avisos dicen qué
/// funciones no se exportan porque sus tipos no cruzan la frontera.
pub fn compilar_para_python(
    fuente: &str,
    archivo: &str,
    modulo: &str,
) -> Result<(Compilado, Vec<String>), Error> {
    compilar_programa_para_python(&analizar(fuente)?, archivo, modulo)
}

pub fn compilar_programa_para_python(
    programa: &ast::Programa,
    archivo: &str,
    modulo: &str,
) -> Result<(Compilado, Vec<String>), Error> {
    let revisado = revisado(programa, false)?;
    let (rust, avisos) = generador::generar_modulo(&revisado, archivo, modulo);
    Ok((
        Compilado {
            rust,
            crates: revisado.crates.clone(),
        },
        avisos,
    ))
}

/// Compila las pruebas de un archivo: las funciones `prueba_*` sin parámetros ni valor de
/// regreso. Devuelve también sus nombres, en el orden del archivo.
pub fn compilar_pruebas(fuente: &str, archivo: &str) -> Result<(Compilado, Vec<String>), Error> {
    compilar_programa_pruebas(&analizar(fuente)?, archivo)
}

pub fn compilar_programa_pruebas(
    programa: &ast::Programa,
    archivo: &str,
) -> Result<(Compilado, Vec<String>), Error> {
    let revisado = revisado(programa, false)?;
    let mut pruebas = Vec::new();
    for (funcion, escrita) in revisado.funciones.iter().zip(&programa.funciones) {
        if !funcion.nombre.starts_with("prueba_") {
            continue;
        }
        if !funcion.parametros.is_empty() || funcion.retorno != ir::Tipo::Nada {
            return Err(Error::nuevo(
                format!(
                    "la prueba '{}' no puede recibir parámetros ni regresar un valor",
                    funcion.nombre
                ),
                escrita.posicion,
            )
            .con_ayuda("una prueba se escribe así: función prueba_algo():"));
        }
        pruebas.push(funcion.nombre.clone());
    }
    Ok((
        Compilado {
            rust: generador::generar_pruebas(&revisado, archivo, &pruebas),
            crates: revisado.crates.clone(),
        },
        pruebas,
    ))
}

pub fn compilar(fuente: &str, archivo: &str) -> Result<Compilado, Error> {
    compilar_programa(&analizar(fuente)?, archivo)
}

pub fn compilar_programa(programa: &ast::Programa, archivo: &str) -> Result<Compilado, Error> {
    let revisado = revisado(programa, true)?;
    Ok(Compilado {
        rust: generador::generar(&revisado, archivo),
        crates: revisado.crates.clone(),
    })
}

/// Cuántas lecturas de valores compartidos tiene el programa y cuántas se mueven en lugar
/// de contarse.
pub fn estadisticas(fuente: &str) -> Result<propiedad::Estadisticas, Error> {
    estadisticas_programa(&analizar(fuente)?)
}

pub fn estadisticas_programa(programa: &ast::Programa) -> Result<propiedad::Estadisticas, Error> {
    Ok(propiedad::estadisticas(&revisado(programa, true)?))
}

/// Cada ciclo del programa, con su función, su línea y si se reparte entre núcleos o por qué
/// no. Es lo que muestra `culebra explicar`.
pub fn explicar_paralelismo(fuente: &str) -> Result<Vec<paralelo::Explicacion>, Error> {
    explicar_paralelismo_programa(&analizar(fuente)?)
}

pub fn explicar_paralelismo_programa(
    programa: &ast::Programa,
) -> Result<Vec<paralelo::Explicacion>, Error> {
    Ok(paralelo::explicar(&revisado(programa, true)?))
}

/// Traduce el código de un archivo `.clb` a Python, con la misma salida que el programa
/// compilado.
pub fn traducir_a_python(fuente: &str, archivo: &str) -> Result<String, Error> {
    traducir_programa_a_python(&analizar(fuente)?, archivo)
}

pub fn traducir_programa_a_python(
    programa: &ast::Programa,
    archivo: &str,
) -> Result<String, Error> {
    let revisado = semantico::revisar(programa)?;
    if let Some(usado) = revisado.crates.first() {
        return Err(Error::nuevo(
            format!(
                "el programa usa el crate de Rust {}, que no existe en Python",
                usado.nombre
            ),
            usado.posicion,
        )
        .con_ayuda("un programa con crates de Rust solo se puede compilar, no traducir"));
    }
    Ok(python::traducir(&revisado, archivo))
}

/// Une las letras escritas con un acento combinado (por ejemplo una `o` seguida del acento
/// U+0301, como guardan los textos algunos sistemas) en la letra acentuada de un solo
/// carácter. Sin esto, `función` escrita así no se reconocería como palabra clave.
///
/// Cubre las letras del español: vocales con acento, `ñ` y `ü`.
pub fn normalizar(fuente: &str) -> String {
    let mut resultado = String::with_capacity(fuente.len());
    let mut caracteres = fuente.chars().peekable();
    while let Some(c) = caracteres.next() {
        let compuesta = caracteres.peek().and_then(|&marca| componer(c, marca));
        match compuesta {
            Some(letra) => {
                resultado.push(letra);
                caracteres.next();
            }
            None => resultado.push(c),
        }
    }
    resultado
}

fn componer(base: char, marca: char) -> Option<char> {
    const AGUDO: char = '\u{301}';
    const TILDE: char = '\u{303}';
    const DIERESIS: char = '\u{308}';
    Some(match (base, marca) {
        ('a', AGUDO) => 'á',
        ('e', AGUDO) => 'é',
        ('i', AGUDO) => 'í',
        ('o', AGUDO) => 'ó',
        ('u', AGUDO) => 'ú',
        ('A', AGUDO) => 'Á',
        ('E', AGUDO) => 'É',
        ('I', AGUDO) => 'Í',
        ('O', AGUDO) => 'Ó',
        ('U', AGUDO) => 'Ú',
        ('n', TILDE) => 'ñ',
        ('N', TILDE) => 'Ñ',
        ('u', DIERESIS) => 'ü',
        ('U', DIERESIS) => 'Ü',
        _ => return None,
    })
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn acentos_combinados_se_vuelven_un_caracter() {
        assert_eq!(
            normalizar("funcio\u{301}n an\u{303}o pingu\u{308}ino"),
            "función año pingüino"
        );
    }

    #[test]
    fn la_palabra_clave_con_acento_combinado_funciona() {
        let fuente = "funcio\u{301}n principal():\n    imprimir(\"hola\")\n";
        assert!(compilar_a_rust(fuente, "prueba.clb").is_ok());
    }

    #[test]
    fn saltos_de_linea_de_windows() {
        let unix = "función principal():\n    x = 1\n    imprimir(x)\n";
        let windows = unix.replace('\n', "\r\n");
        assert_eq!(
            compilar_a_rust(&windows, "a.clb"),
            compilar_a_rust(unix, "a.clb")
        );
    }
}
