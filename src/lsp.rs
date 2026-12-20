//! `culebra lsp`: un servidor del protocolo de lenguaje (LSP) para que los editores marquen
//! errores mientras escribes, formateen, salten a una definición y completen nombres.
//!
//! Habla JSON-RPC por la entrada y salida estándar. Revisa con el mismo compilador que
//! `culebra correr`, así que el editor marca exactamente los errores que daría la terminal.

use std::collections::{BTreeMap, HashMap};
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

use crate::Fuentes;
use crate::ast;
use crate::error::{Error, LINEAS_POR_ARCHIVO, Posicion};
use crate::json::Json;

/// Las funciones de la biblioteca estándar: módulo, nombre, firma y qué hace.
const BIBLIOTECA: &[(&str, &str, &str, &str)] = &[
    (
        "mate",
        "raíz",
        "raíz(x: Decimal) -> Decimal",
        "La raíz cuadrada.",
    ),
    (
        "mate",
        "piso",
        "piso(x: Decimal) -> Entero",
        "El entero más grande que no pasa de x.",
    ),
    (
        "mate",
        "techo",
        "techo(x: Decimal) -> Entero",
        "El entero más chico que no es menor que x.",
    ),
    (
        "mate",
        "seno",
        "seno(x: Decimal) -> Decimal",
        "El seno de x, en radianes.",
    ),
    (
        "mate",
        "coseno",
        "coseno(x: Decimal) -> Decimal",
        "El coseno de x, en radianes.",
    ),
    (
        "mate",
        "tangente",
        "tangente(x: Decimal) -> Decimal",
        "La tangente de x, en radianes.",
    ),
    (
        "mate",
        "exp",
        "exp(x: Decimal) -> Decimal",
        "e elevado a x.",
    ),
    (
        "mate",
        "log",
        "log(x: Decimal) -> Decimal",
        "El logaritmo natural.",
    ),
    (
        "mate",
        "log10",
        "log10(x: Decimal) -> Decimal",
        "El logaritmo base 10.",
    ),
    ("mate", "PI", "PI: Decimal", "3.141592653589793"),
    ("mate", "E", "E: Decimal", "2.718281828459045"),
    (
        "tiempo",
        "ahora",
        "ahora() -> Decimal",
        "Los segundos desde el 1 de enero de 1970.",
    ),
    (
        "tiempo",
        "reloj",
        "reloj() -> Decimal",
        "Un reloj para medir cuánto tarda algo.",
    ),
    (
        "tiempo",
        "dormir",
        "dormir(segundos: Decimal)",
        "Espera esos segundos.",
    ),
    (
        "azar",
        "semilla",
        "semilla(n: Entero)",
        "Fija la semilla; da los mismos números que Python.",
    ),
    (
        "azar",
        "entero",
        "entero(desde: Entero, hasta: Entero) -> Entero",
        "Un entero entre desde y hasta, los dos incluidos.",
    ),
    (
        "azar",
        "decimal",
        "decimal() -> Decimal",
        "Un decimal entre 0 y 1, sin el 1.",
    ),
    (
        "azar",
        "elegir",
        "elegir(lista: Lista[T]) -> T",
        "Un elemento de la lista.",
    ),
    (
        "azar",
        "barajar",
        "barajar(lista: Lista[T])",
        "Revuelve la lista en su lugar.",
    ),
    (
        "json",
        "leer",
        "leer(texto: Texto) -> Resultado[Json, Texto]",
        "Lee un texto JSON.",
    ),
    (
        "json",
        "escribir",
        "escribir(valor: Json) -> Texto",
        "Escribe un valor como JSON.",
    ),
    (
        "archivo",
        "leer",
        "leer(ruta: Texto) -> Texto",
        "Todo el texto del archivo.",
    ),
    (
        "archivo",
        "líneas",
        "líneas(ruta: Texto) -> Lista[Texto]",
        "Las líneas del archivo.",
    ),
    (
        "archivo",
        "escribir",
        "escribir(ruta: Texto, texto: Texto)",
        "Crea el archivo o reemplaza lo que tenía.",
    ),
    (
        "archivo",
        "agregar",
        "agregar(ruta: Texto, texto: Texto)",
        "Agrega el texto al final del archivo.",
    ),
    (
        "archivo",
        "existe",
        "existe(ruta: Texto) -> Booleano",
        "Si el archivo existe.",
    ),
    (
        "archivo",
        "borrar",
        "borrar(ruta: Texto)",
        "Borra el archivo.",
    ),
    (
        "sistema",
        "argumentos",
        "argumentos() -> Lista[Texto]",
        "Los argumentos con que se corrió el programa.",
    ),
    (
        "sistema",
        "variable",
        "variable(nombre: Texto) -> Opción[Texto]",
        "Una variable de entorno.",
    ),
    (
        "sistema",
        "salir",
        "salir(código: Entero)",
        "Termina el programa con ese código.",
    ),
];

/// Las funciones que no necesitan `usar`: nombre, firma y qué hace.
const INTEGRADAS: &[(&str, &str, &str)] = &[
    (
        "imprimir",
        "imprimir(valor)",
        "Muestra el valor y un salto de línea.",
    ),
    (
        "texto",
        "texto(valor) -> Texto",
        "El valor como texto, igual que lo imprime imprimir.",
    ),
    (
        "entero",
        "entero(valor) -> Entero",
        "Convierte un decimal o un texto en entero.",
    ),
    (
        "decimal",
        "decimal(valor) -> Decimal",
        "Convierte un entero o un texto en decimal.",
    ),
    (
        "longitud",
        "longitud(valor) -> Entero",
        "Cuántos elementos tiene una lista, un texto o un diccionario.",
    ),
    (
        "rango",
        "rango(fin) | rango(inicio, fin) | rango(inicio, fin, paso)",
        "Los enteros desde inicio hasta fin, sin fin.",
    ),
    ("algo", "algo(valor) -> Opción[T]", "Una opción con valor."),
    (
        "ok",
        "ok(valor) -> Resultado[T, E]",
        "Un resultado que salió bien.",
    ),
    (
        "error",
        "error(valor) -> Resultado[T, E]",
        "Un resultado que falló.",
    ),
    (
        "leer_línea",
        "leer_línea() -> Opción[Texto]",
        "Una línea de la entrada; nada al terminar.",
    ),
    ("max", "max(a, b, ...) | max(lista)", "El mayor."),
    ("min", "min(a, b, ...) | min(lista)", "El menor."),
    ("abs", "abs(x)", "El valor absoluto."),
    ("suma", "suma(lista)", "La suma de los elementos."),
    (
        "redondear",
        "redondear(x: Decimal) -> Entero | redondear(x: Decimal, decimales: Entero) -> Decimal",
        "Redondea como Python: un empate va al par.",
    ),
    (
        "ordenado",
        "ordenado(lista) -> Lista",
        "Una copia ordenada de la lista.",
    ),
    (
        "afirmar",
        "afirmar(condición: Booleano) | afirmar(condición: Booleano, mensaje: Texto)",
        "Detiene el programa, o la prueba, si la condición es falsa.",
    ),
];

const PALABRAS_CLAVE: &[&str] = &[
    "función",
    "regresa",
    "si",
    "sino",
    "mientras",
    "para",
    "en",
    "romper",
    "continuar",
    "estructura",
    "enumeración",
    "coincidir",
    "caso",
    "nada",
    "usar",
    "importar",
    "verdadero",
    "falso",
    "y",
    "o",
    "no",
];

const TIPOS: &[&str] = &[
    "Entero",
    "Decimal",
    "Texto",
    "Booleano",
    "Nada",
    "Lista",
    "Diccionario",
    "Opción",
    "Resultado",
    "Tupla",
    "Función",
];

/// Lee mensajes de `entrada` y escribe las respuestas en `salida` hasta que el editor pide
/// salir. Regresa el código de salida: 0 si antes pidió `shutdown`, 1 si no.
pub fn servir(entrada: impl BufRead, mut salida: impl Write) -> io::Result<i32> {
    let mut entrada = entrada;
    let mut servidor = Servidor::default();
    while let Some(mensaje) = leer_mensaje(&mut entrada)? {
        let Some(mensaje) = crate::json::leer(&mensaje) else {
            continue;
        };
        if mensaje.campo("method").and_then(Json::texto) == Some("exit") {
            return Ok(if servidor.apagado { 0 } else { 1 });
        }
        for respuesta in servidor.atender(&mensaje) {
            escribir_mensaje(&mut salida, &respuesta)?;
        }
    }
    Ok(if servidor.apagado { 0 } else { 1 })
}

fn leer_mensaje(entrada: &mut impl BufRead) -> io::Result<Option<String>> {
    let mut largo = None;
    loop {
        let mut linea = String::new();
        if entrada.read_line(&mut linea)? == 0 {
            return Ok(None);
        }
        let linea = linea.trim_end();
        if linea.is_empty() {
            break;
        }
        if let Some((nombre, valor)) = linea.split_once(':')
            && nombre.eq_ignore_ascii_case("content-length")
        {
            largo = valor.trim().parse::<usize>().ok();
        }
    }
    let Some(largo) = largo else {
        return Ok(Some(String::new()));
    };
    let mut cuerpo = vec![0; largo];
    entrada.read_exact(&mut cuerpo)?;
    Ok(Some(String::from_utf8_lossy(&cuerpo).into_owned()))
}

fn escribir_mensaje(salida: &mut impl Write, mensaje: &Json) -> io::Result<()> {
    let cuerpo = mensaje.escribir();
    write!(salida, "Content-Length: {}\r\n\r\n{cuerpo}", cuerpo.len())?;
    salida.flush()
}

struct Documento {
    uri: String,
    texto: String,
}

/// Un programa que sí se pudo leer, para completar y saltar mientras el archivo abierto
/// tiene un error a medio escribir.
struct Cargado {
    fuentes: Fuentes,
    programa: ast::Programa,
}

#[derive(Default)]
pub struct Servidor {
    documentos: BTreeMap<PathBuf, Documento>,
    /// Por cada documento abierto, los archivos donde su revisión publicó errores, para
    /// limpiarlos cuando se corrijan.
    marcados: HashMap<PathBuf, Vec<String>>,
    ultimo_bueno: HashMap<PathBuf, Cargado>,
    apagado: bool,
}

impl Servidor {
    /// Atiende un mensaje y regresa lo que hay que mandarle al editor: la respuesta, si el
    /// mensaje la espera, y los errores que cambiaron.
    pub fn atender(&mut self, mensaje: &Json) -> Vec<Json> {
        let metodo = mensaje.campo("method").and_then(Json::texto).unwrap_or("");
        let id = mensaje.campo("id").cloned();
        let parametros = mensaje.campo("params").cloned().unwrap_or(Json::Nulo);
        let mut salida = Vec::new();
        let resultado = match metodo {
            "initialize" => Some(capacidades()),
            "shutdown" => {
                self.apagado = true;
                Some(Json::Nulo)
            }
            "textDocument/didOpen" => {
                if let (Some(uri), Some(texto)) = (
                    parametros
                        .ruta(&["textDocument", "uri"])
                        .and_then(Json::texto),
                    parametros
                        .ruta(&["textDocument", "text"])
                        .and_then(Json::texto),
                ) {
                    self.abrir(uri, texto.to_string());
                    salida.extend(self.revisar_todo());
                }
                None
            }
            "textDocument/didChange" => {
                let uri = parametros
                    .ruta(&["textDocument", "uri"])
                    .and_then(Json::texto);
                // Sincronización completa: el último cambio trae el texto entero.
                let texto = parametros
                    .campo("contentChanges")
                    .and_then(Json::lista)
                    .and_then(|cambios| cambios.last())
                    .and_then(|cambio| cambio.campo("text"))
                    .and_then(Json::texto);
                if let (Some(uri), Some(texto)) = (uri, texto) {
                    self.abrir(uri, texto.to_string());
                    salida.extend(self.revisar_todo());
                }
                None
            }
            "textDocument/didSave" => {
                salida.extend(self.revisar_todo());
                None
            }
            "textDocument/didClose" => {
                if let Some(ruta) = parametros
                    .ruta(&["textDocument", "uri"])
                    .and_then(Json::texto)
                    .and_then(uri_a_ruta)
                {
                    self.documentos.remove(&ruta);
                    self.ultimo_bueno.remove(&ruta);
                    for uri in self.marcados.remove(&ruta).unwrap_or_default() {
                        salida.push(diagnosticos(&uri, Vec::new()));
                    }
                    salida.extend(self.revisar_todo());
                }
                None
            }
            "textDocument/formatting" => Some(self.formatear(&parametros)),
            "textDocument/definition" => Some(self.definicion(&parametros)),
            "textDocument/hover" => Some(self.descripcion(&parametros)),
            "textDocument/completion" => Some(self.completar(&parametros)),
            _ => {
                if let Some(id) = id.clone()
                    && !metodo.starts_with("$/")
                {
                    salida.push(Json::objeto(vec![
                        ("jsonrpc", Json::Texto("2.0".into())),
                        ("id", id),
                        (
                            "error",
                            Json::objeto(vec![
                                ("code", Json::Numero(-32601.0)),
                                (
                                    "message",
                                    Json::Texto(format!("culebra lsp no conoce {metodo}")),
                                ),
                            ]),
                        ),
                    ]));
                }
                None
            }
        };
        if let (Some(id), Some(resultado)) = (id, resultado) {
            salida.insert(
                0,
                Json::objeto(vec![
                    ("jsonrpc", Json::Texto("2.0".into())),
                    ("id", id),
                    ("result", resultado),
                ]),
            );
        }
        salida
    }

    fn abrir(&mut self, uri: &str, texto: String) {
        if let Some(ruta) = uri_a_ruta(uri) {
            self.documentos.insert(
                ruta,
                Documento {
                    uri: uri.to_string(),
                    texto,
                },
            );
        }
    }

    fn texto_de(&self, ruta: &Path) -> io::Result<String> {
        match self.documentos.get(ruta) {
            Some(documento) => Ok(documento.texto.clone()),
            None => std::fs::read_to_string(ruta),
        }
    }

    fn uri_de(&self, ruta: &Path) -> String {
        self.documentos
            .get(ruta)
            .map(|documento| documento.uri.clone())
            .unwrap_or_else(|| ruta_a_uri(ruta))
    }

    fn cargar(&self, ruta: &Path) -> (Fuentes, Result<ast::Programa, Error>) {
        crate::cargar_con(ruta, &|r| self.texto_de(r))
    }

    /// Revisa cada documento abierto, porque cambiar un módulo puede arreglar o romper a
    /// quien lo importa.
    fn revisar_todo(&mut self) -> Vec<Json> {
        let rutas: Vec<PathBuf> = self.documentos.keys().cloned().collect();
        let mut salida = Vec::new();
        let mut por_archivo: BTreeMap<String, Vec<Json>> = BTreeMap::new();
        for ruta in rutas {
            let (fuentes, programa) = self.cargar(&ruta);
            let error = match programa {
                Ok(programa) => {
                    let revision = crate::revisar_programa(&programa);
                    self.ultimo_bueno.insert(
                        ruta.clone(),
                        Cargado {
                            fuentes: fuentes.clone(),
                            programa,
                        },
                    );
                    revision.err()
                }
                Err(error) => Some(error),
            };
            let anteriores = self.marcados.remove(&ruta).unwrap_or_default();
            let mut ahora = Vec::new();
            if let Some(error) = error {
                let (archivo, diagnostico) = self.diagnostico(&ruta, &fuentes, &error);
                por_archivo
                    .entry(archivo.clone())
                    .or_default()
                    .push(diagnostico);
                ahora.push(archivo);
            }
            for uri in anteriores {
                if !ahora.contains(&uri) {
                    por_archivo.entry(uri).or_default();
                }
            }
            // Que el documento abierto siempre quede publicado, aunque sea sin errores.
            por_archivo.entry(self.uri_de(&ruta)).or_default();
            self.marcados.insert(ruta, ahora);
        }
        for (uri, lista) in por_archivo {
            let mut vistos = Vec::new();
            for diagnostico in lista {
                if !vistos.contains(&diagnostico) {
                    vistos.push(diagnostico);
                }
            }
            salida.push(diagnosticos(&uri, vistos));
        }
        salida
    }

    /// El archivo donde ocurrió el error y su diagnóstico para el editor.
    fn diagnostico(&self, raiz: &Path, fuentes: &Fuentes, error: &Error) -> (String, Json) {
        let indice = error.posicion.linea / LINEAS_POR_ARCHIVO;
        let ruta = fuentes
            .archivos
            .get(indice)
            .map(|(nombre, _)| PathBuf::from(nombre))
            .unwrap_or_else(|| raiz.to_path_buf());
        let local = Posicion {
            linea: error.posicion.linea - indice * LINEAS_POR_ARCHIVO,
            columna: error.posicion.columna,
        };
        let texto = self
            .texto_de(&ruta)
            .map(|t| crate::normalizar(&t))
            .unwrap_or_default();
        let mut mensaje = error.mensaje.clone();
        if let Some(ayuda) = &error.ayuda {
            mensaje.push_str("\nayuda: ");
            mensaje.push_str(ayuda);
        }
        let diagnostico = Json::objeto(vec![
            ("range", rango_de_palabra(&texto, local)),
            ("severity", Json::Numero(1.0)),
            ("source", Json::Texto("culebra".into())),
            ("message", Json::Texto(mensaje)),
        ]);
        (self.uri_de(&ruta), diagnostico)
    }

    fn formatear(&self, parametros: &Json) -> Json {
        let Some(ruta) = parametros
            .ruta(&["textDocument", "uri"])
            .and_then(Json::texto)
            .and_then(uri_a_ruta)
        else {
            return Json::Nulo;
        };
        let Ok(original) = self.texto_de(&ruta) else {
            return Json::Nulo;
        };
        let Ok(formateado) = crate::formateador::formatear(&crate::normalizar(&original)) else {
            // Con un error de sintaxis no se formatea; el error ya está marcado.
            return Json::Nulo;
        };
        if formateado == original {
            return Json::Lista(Vec::new());
        }
        let lineas = original.split('\n').count();
        Json::Lista(vec![Json::objeto(vec![
            ("range", rango(0, 0, lineas, 0)),
            ("newText", Json::Texto(formateado)),
        ])])
    }

    /// El programa del documento y la posición del cursor: la palabra bajo él y, si va
    /// después de un punto, lo que está antes del punto.
    fn contexto(&self, parametros: &Json) -> Option<Contexto<'_>> {
        let ruta = parametros
            .ruta(&["textDocument", "uri"])
            .and_then(Json::texto)
            .and_then(uri_a_ruta)?;
        let linea = parametros
            .ruta(&["position", "line"])
            .and_then(Json::numero)? as usize;
        let caracter = parametros
            .ruta(&["position", "character"])
            .and_then(Json::numero)? as usize;
        let texto = crate::normalizar(&self.texto_de(&ruta).ok()?);
        let renglon = texto.split('\n').nth(linea).unwrap_or("");
        let letras: Vec<char> = renglon.chars().collect();
        let columna = utf16_a_columna(renglon, caracter);
        let mut inicio = columna;
        while inicio > 0 && es_de_nombre(letras[inicio - 1]) {
            inicio -= 1;
        }
        let mut fin = columna;
        while fin < letras.len() && es_de_nombre(letras[fin]) {
            fin += 1;
        }
        let palabra: String = letras[inicio..fin].iter().collect();
        let antes_del_cursor: String = letras[inicio..columna].iter().collect();
        let calificador = if inicio > 0 && letras[inicio - 1] == '.' {
            let mut desde = inicio - 1;
            while desde > 0 && es_de_nombre(letras[desde - 1]) {
                desde -= 1;
            }
            Some(letras[desde..inicio - 1].iter().collect::<String>())
        } else {
            None
        };
        let cargado = self.ultimo_bueno.get(&ruta)?;
        Some(Contexto {
            cargado,
            palabra,
            antes_del_cursor,
            calificador,
        })
    }

    fn definicion(&self, parametros: &Json) -> Json {
        let Some(contexto) = self.contexto(parametros) else {
            return Json::Nulo;
        };
        let programa = &contexto.cargado.programa;
        if let Some(indice) = programa
            .modulos
            .iter()
            .find(|(m, _)| *m == contexto.palabra)
            .map(|(_, indice)| *indice)
        {
            return self.ubicacion(
                &contexto.cargado.fuentes,
                Posicion {
                    linea: indice * LINEAS_POR_ARCHIVO + 1,
                    columna: 1,
                },
            );
        }
        match buscar_definicion(programa, &contexto.palabra) {
            Some(definicion) => self.ubicacion(&contexto.cargado.fuentes, definicion.posicion()),
            None => Json::Nulo,
        }
    }

    fn ubicacion(&self, fuentes: &Fuentes, posicion: Posicion) -> Json {
        let indice = posicion.linea / LINEAS_POR_ARCHIVO;
        let Some((nombre, _)) = fuentes.archivos.get(indice) else {
            return Json::Nulo;
        };
        let ruta = PathBuf::from(nombre);
        let local = Posicion {
            linea: posicion.linea - indice * LINEAS_POR_ARCHIVO,
            columna: posicion.columna,
        };
        let texto = self
            .texto_de(&ruta)
            .map(|t| crate::normalizar(&t))
            .unwrap_or_default();
        Json::objeto(vec![
            ("uri", Json::Texto(self.uri_de(&ruta))),
            ("range", rango_de_palabra(&texto, local)),
        ])
    }

    fn descripcion(&self, parametros: &Json) -> Json {
        let Some(contexto) = self.contexto(parametros) else {
            return Json::Nulo;
        };
        if contexto.palabra.is_empty() {
            return Json::Nulo;
        }
        let programa = &contexto.cargado.programa;
        let (firma, nota) = if let Some(modulo) = &contexto.calificador
            && let Some((_, _, firma, nota)) = BIBLIOTECA
                .iter()
                .find(|(m, n, ..)| m == modulo && iguales(n, &contexto.palabra))
            && usa_modulo(programa, modulo)
        {
            (format!("{modulo}.{firma}"), Some(nota.to_string()))
        } else if let Some(definicion) = buscar_definicion(programa, &contexto.palabra) {
            (definicion.firma(), None)
        } else if contexto.calificador.is_none()
            && let Some((_, firma, nota)) = INTEGRADAS
                .iter()
                .find(|(n, ..)| iguales(n, &contexto.palabra))
        {
            (firma.to_string(), Some(nota.to_string()))
        } else {
            return Json::Nulo;
        };
        let mut valor = format!("```culebra\n{firma}\n```");
        if let Some(nota) = nota {
            valor.push_str("\n\n");
            valor.push_str(&nota);
        }
        Json::objeto(vec![(
            "contents",
            Json::objeto(vec![
                ("kind", Json::Texto("markdown".into())),
                ("value", Json::Texto(valor)),
            ]),
        )])
    }

    fn completar(&self, parametros: &Json) -> Json {
        let Some(contexto) = self.contexto(parametros) else {
            return Json::Lista(Vec::new());
        };
        let programa = &contexto.cargado.programa;
        let mut opciones: Vec<(String, u8, String)> = Vec::new();
        match &contexto.calificador {
            Some(modulo) if usa_modulo(programa, modulo) => {
                for (m, nombre, firma, _) in BIBLIOTECA {
                    if m == modulo {
                        let tipo = if nombre
                            .chars()
                            .all(|c| c.is_uppercase() || c.is_ascii_digit())
                        {
                            CONSTANTE
                        } else {
                            FUNCION
                        };
                        opciones.push((nombre.to_string(), tipo, firma.to_string()));
                    }
                }
            }
            Some(modulo) => {
                // Sin saber el tipo de la variable, se ofrecen los métodos de todas las
                // estructuras.
                if !programa.modulos.iter().any(|(m, _)| m == modulo) {
                    for funcion in &programa.funciones {
                        if let Some((_, metodo)) =
                            funcion.nombre.split_once(ast::SEPARADOR_DE_METODO)
                        {
                            opciones.push((
                                metodo.to_string(),
                                FUNCION,
                                Definicion::Funcion(funcion).firma(),
                            ));
                        }
                    }
                }
                if let Some((_, indice)) = programa.modulos.iter().find(|(m, _)| m == modulo) {
                    for definicion in definiciones(programa) {
                        let nombre = definicion.nombre();
                        if definicion.posicion().linea / LINEAS_POR_ARCHIVO == *indice
                            && !nombre.starts_with('_')
                            && !matches!(definicion, Definicion::Variante(..))
                        {
                            opciones.push((
                                nombre.to_string(),
                                definicion.tipo(),
                                definicion.firma(),
                            ));
                        }
                    }
                }
            }
            None => {
                for palabra in PALABRAS_CLAVE {
                    opciones.push((palabra.to_string(), PALABRA_CLAVE, String::new()));
                }
                for tipo in TIPOS {
                    opciones.push((tipo.to_string(), ESTRUCTURA, String::new()));
                }
                for (nombre, firma, _) in INTEGRADAS {
                    opciones.push((nombre.to_string(), FUNCION, firma.to_string()));
                }
                for (modulo, _) in &programa.modulos {
                    opciones.push((modulo.clone(), MODULO, format!("importar {modulo}")));
                }
                for uso in &programa.usos {
                    if let [es, modulo] = uso.ruta.as_slice()
                        && es == "es"
                    {
                        opciones.push((modulo.clone(), MODULO, format!("usar es::{modulo}")));
                    }
                }
                for definicion in definiciones(programa)
                    .filter(|d| !d.nombre().contains(ast::SEPARADOR_DE_METODO))
                {
                    opciones.push((
                        definicion.nombre().to_string(),
                        definicion.tipo(),
                        definicion.firma(),
                    ));
                }
            }
        }
        let mut vistas = Vec::new();
        let elementos = opciones
            .into_iter()
            .filter(|(nombre, ..)| nombre.starts_with(&contexto.antes_del_cursor))
            .filter(|(nombre, ..)| {
                let nuevo = !vistas.contains(nombre);
                vistas.push(nombre.clone());
                nuevo
            })
            .map(|(nombre, tipo, detalle)| {
                let mut campos = vec![
                    ("label", Json::Texto(nombre)),
                    ("kind", Json::Numero(f64::from(tipo))),
                ];
                if !detalle.is_empty() {
                    campos.push(("detail", Json::Texto(detalle)));
                }
                Json::objeto(campos)
            })
            .collect();
        Json::Lista(elementos)
    }
}

// Los tipos de elemento de completado del protocolo.
const FUNCION: u8 = 3;
const MODULO: u8 = 9;
const ENUMERACION: u8 = 13;
const PALABRA_CLAVE: u8 = 14;
const VARIANTE: u8 = 20;
const CONSTANTE: u8 = 21;
const ESTRUCTURA: u8 = 22;

struct Contexto<'a> {
    cargado: &'a Cargado,
    palabra: String,
    antes_del_cursor: String,
    calificador: Option<String>,
}

enum Definicion<'a> {
    Funcion(&'a ast::Funcion),
    Estructura(&'a ast::Estructura),
    Enumeracion(&'a ast::Enumeracion),
    Variante(&'a ast::Enumeracion, &'a ast::Variante),
}

impl Definicion<'_> {
    fn nombre(&self) -> &str {
        match self {
            Definicion::Funcion(f) => &f.nombre,
            Definicion::Estructura(e) => &e.nombre,
            Definicion::Enumeracion(e) => &e.nombre,
            Definicion::Variante(_, v) => &v.nombre,
        }
    }

    fn posicion(&self) -> Posicion {
        match self {
            Definicion::Funcion(f) => f.posicion,
            Definicion::Estructura(e) => e.posicion,
            Definicion::Enumeracion(e) => e.posicion,
            Definicion::Variante(_, v) => v.posicion,
        }
    }

    fn tipo(&self) -> u8 {
        match self {
            Definicion::Funcion(_) => FUNCION,
            Definicion::Estructura(_) => ESTRUCTURA,
            Definicion::Enumeracion(_) => ENUMERACION,
            Definicion::Variante(..) => VARIANTE,
        }
    }

    /// Cómo se ve la definición, para mostrarla al pasar el cursor.
    fn firma(&self) -> String {
        match self {
            Definicion::Funcion(f) => {
                let mut firma = format!(
                    "función {}({})",
                    ast::nombre_visible(&f.nombre),
                    parametros(&f.parametros)
                );
                if let Some(retorno) = &f.retorno {
                    firma.push_str(" -> ");
                    firma.push_str(&tipo_escrito(retorno));
                }
                firma
            }
            Definicion::Estructura(e) => {
                let mut firma = format!("estructura {}:", e.nombre);
                for campo in &e.campos {
                    firma.push_str(&format!(
                        "\n    {}: {}",
                        campo.nombre,
                        tipo_escrito(&campo.tipo)
                    ));
                }
                firma
            }
            Definicion::Enumeracion(e) => {
                let mut firma = format!("enumeración {}:", e.nombre);
                for variante in &e.variantes {
                    firma.push_str("\n    ");
                    firma.push_str(&variante_escrita(variante));
                }
                firma
            }
            Definicion::Variante(e, v) => format!("{}.{}", e.nombre, variante_escrita(v)),
        }
    }
}

fn definiciones(programa: &ast::Programa) -> impl Iterator<Item = Definicion<'_>> {
    let funciones = programa.funciones.iter().map(Definicion::Funcion);
    let estructuras = programa.estructuras.iter().map(Definicion::Estructura);
    let enumeraciones = programa.enumeraciones.iter().flat_map(|e| {
        std::iter::once(Definicion::Enumeracion(e))
            .chain(e.variantes.iter().map(move |v| Definicion::Variante(e, v)))
    });
    funciones.chain(estructuras).chain(enumeraciones)
}

fn buscar_definicion<'a>(programa: &'a ast::Programa, nombre: &str) -> Option<Definicion<'a>> {
    if nombre.is_empty() {
        return None;
    }
    // Un método se encuentra por su nombre corto: `distancia` en `p.distancia()`.
    definiciones(programa).find(|d| {
        let completo = d.nombre();
        let corto = completo
            .rsplit_once(ast::SEPARADOR_DE_METODO)
            .map_or(completo, |(_, metodo)| metodo);
        iguales(corto, nombre)
    })
}

fn usa_modulo(programa: &ast::Programa, modulo: &str) -> bool {
    programa.usos.iter().any(|uso| uso.ruta == ["es", modulo])
}

/// Culebra acepta `raiz` por `raíz` en la biblioteca, así que el editor también.
fn iguales(a: &str, b: &str) -> bool {
    a == b || sin_acentos(a) == sin_acentos(b)
}

fn sin_acentos(texto: &str) -> String {
    texto
        .chars()
        .map(|c| match c {
            'á' => 'a',
            'é' => 'e',
            'í' => 'i',
            'ó' => 'o',
            'ú' | 'ü' => 'u',
            otro => otro,
        })
        .collect()
}

fn parametros(lista: &[ast::Parametro]) -> String {
    lista
        .iter()
        .map(|p| format!("{}: {}", p.nombre, tipo_escrito(&p.tipo)))
        .collect::<Vec<_>>()
        .join(", ")
}

fn variante_escrita(variante: &ast::Variante) -> String {
    if variante.campos.is_empty() {
        variante.nombre.clone()
    } else {
        format!("{}({})", variante.nombre, parametros(&variante.campos))
    }
}

fn tipo_escrito(tipo: &ast::TipoEscrito) -> String {
    if tipo.argumentos.is_empty() {
        tipo.nombre.clone()
    } else {
        let argumentos: Vec<String> = tipo.argumentos.iter().map(tipo_escrito).collect();
        format!("{}[{}]", tipo.nombre, argumentos.join(", "))
    }
}

fn es_de_nombre(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn capacidades() -> Json {
    Json::objeto(vec![
        (
            "capabilities",
            Json::objeto(vec![
                (
                    "textDocumentSync",
                    Json::objeto(vec![
                        ("openClose", Json::Booleano(true)),
                        ("change", Json::Numero(1.0)),
                        ("save", Json::Booleano(true)),
                    ]),
                ),
                ("documentFormattingProvider", Json::Booleano(true)),
                ("definitionProvider", Json::Booleano(true)),
                ("hoverProvider", Json::Booleano(true)),
                (
                    "completionProvider",
                    Json::objeto(vec![(
                        "triggerCharacters",
                        Json::Lista(vec![Json::Texto(".".into())]),
                    )]),
                ),
            ]),
        ),
        (
            "serverInfo",
            Json::objeto(vec![
                ("name", Json::Texto("culebra".into())),
                ("version", Json::Texto(env!("CARGO_PKG_VERSION").into())),
            ]),
        ),
    ])
}

fn diagnosticos(uri: &str, lista: Vec<Json>) -> Json {
    Json::objeto(vec![
        ("jsonrpc", Json::Texto("2.0".into())),
        (
            "method",
            Json::Texto("textDocument/publishDiagnostics".into()),
        ),
        (
            "params",
            Json::objeto(vec![
                ("uri", Json::Texto(uri.to_string())),
                ("diagnostics", Json::Lista(lista)),
            ]),
        ),
    ])
}

fn rango(linea: usize, caracter: usize, linea_fin: usize, caracter_fin: usize) -> Json {
    let punto = |linea: usize, caracter: usize| {
        Json::objeto(vec![
            ("line", Json::Numero(linea as f64)),
            ("character", Json::Numero(caracter as f64)),
        ])
    };
    Json::objeto(vec![
        ("start", punto(linea, caracter)),
        ("end", punto(linea_fin, caracter_fin)),
    ])
}

/// El rango del editor para una posición de Culebra: desde la columna hasta el final de la
/// palabra que empieza ahí, o un solo carácter. El editor cuenta en UTF-16 y desde cero.
fn rango_de_palabra(texto: &str, posicion: Posicion) -> Json {
    let linea = posicion.linea.saturating_sub(1);
    let renglon = texto.split('\n').nth(linea).unwrap_or("");
    let letras: Vec<char> = renglon.chars().collect();
    let inicio = posicion.columna.saturating_sub(1).min(letras.len());
    let mut fin = inicio;
    while fin < letras.len() && es_de_nombre(letras[fin]) {
        fin += 1;
    }
    if fin == inicio {
        fin = (inicio + 1).min(letras.len());
    }
    let utf16 = |hasta: usize| -> usize { letras[..hasta].iter().map(|c| c.len_utf16()).sum() };
    rango(linea, utf16(inicio), linea, utf16(fin))
}

/// La columna en caracteres de una posición del editor, que cuenta en UTF-16.
fn utf16_a_columna(renglon: &str, caracter: usize) -> usize {
    let mut contadas = 0;
    for (columna, c) in renglon.chars().enumerate() {
        if contadas >= caracter {
            return columna;
        }
        contadas += c.len_utf16();
    }
    renglon.chars().count()
}

/// `file:///home/ana/mi%20programa.clb` → `/home/ana/mi programa.clb`. En Windows,
/// `file:///c%3A/proyecto/a.clb` → `c:/proyecto/a.clb`.
pub fn uri_a_ruta(uri: &str) -> Option<PathBuf> {
    let resto = uri.strip_prefix("file://")?;
    let bytes = resto.as_bytes();
    let mut decodificado = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let Some(byte) = resto
                .get(i + 1..i + 3)
                .and_then(|hex| u8::from_str_radix(hex, 16).ok())
        {
            decodificado.push(byte);
            i += 3;
        } else {
            decodificado.push(bytes[i]);
            i += 1;
        }
    }
    let mut ruta = String::from_utf8(decodificado).ok()?;
    let con_unidad = ruta.len() >= 3
        && ruta.starts_with('/')
        && ruta.as_bytes()[1].is_ascii_alphabetic()
        && ruta.as_bytes()[2] == b':';
    if con_unidad {
        ruta.remove(0);
    }
    Some(PathBuf::from(ruta))
}

pub fn ruta_a_uri(ruta: &Path) -> String {
    let texto = ruta.to_string_lossy().replace('\\', "/");
    let mut uri = String::from("file://");
    if !texto.starts_with('/') {
        uri.push('/');
    }
    for byte in texto.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-_.~".contains(&byte) {
            uri.push(byte as char);
        } else {
            uri.push_str(&format!("%{byte:02X}"));
        }
    }
    uri
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn rutas_y_uris() {
        let ruta = Path::new("/home/ana/mi programa/años.clb");
        let uri = ruta_a_uri(ruta);
        assert_eq!(uri, "file:///home/ana/mi%20programa/a%C3%B1os.clb");
        assert_eq!(uri_a_ruta(&uri).unwrap(), ruta);
        assert_eq!(
            uri_a_ruta("file:///c%3A/proyecto/a.clb").unwrap(),
            Path::new("c:/proyecto/a.clb")
        );
    }

    #[test]
    fn las_columnas_cuentan_en_utf16() {
        // 🐍 ocupa dos unidades UTF-16 y un carácter.
        let texto = "x = \"🐍\" + nombre\n";
        let rango = rango_de_palabra(
            texto,
            Posicion {
                linea: 1,
                columna: 11,
            },
        );
        assert_eq!(
            rango.ruta(&["start", "character"]).and_then(Json::numero),
            Some(11.0)
        );
        assert_eq!(
            rango.ruta(&["end", "character"]).and_then(Json::numero),
            Some(17.0)
        );
        assert_eq!(utf16_a_columna("x = \"🐍\" + nombre", 11), 10);
    }

    #[test]
    fn la_biblioteca_del_editor_existe_en_el_compilador() {
        for (modulo, nombre, ..) in BIBLIOTECA {
            let uso = if *modulo == "mate" && (*nombre == "PI" || *nombre == "E") {
                format!("{modulo}.{nombre}")
            } else {
                format!("{modulo}.{nombre}()")
            };
            let programa = format!("usar es::{modulo}\n\nfunción principal():\n    x = {uso}\n");
            if let Err(error) = crate::compilar(&programa, "prueba.clb") {
                assert!(
                    !error.mensaje.contains("no tiene la función"),
                    "{modulo}.{nombre}: {}",
                    error.mensaje
                );
            }
        }
        for (nombre, ..) in INTEGRADAS {
            let programa = format!("función principal():\n    {nombre}()\n");
            if let Err(error) = crate::compilar(&programa, "prueba.clb") {
                assert!(
                    !error.mensaje.starts_with("no existe la función"),
                    "{nombre}: {}",
                    error.mensaje
                );
            }
        }
    }
}
