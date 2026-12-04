//! `culebra lsp` de punta a punta: un editor de mentiras le manda mensajes por la entrada
//! estándar y revisa lo que contesta.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use culebra::json::{self, Json};
use culebra::lsp::ruta_a_uri;

struct Editor {
    proceso: Child,
    entrada: ChildStdin,
    salida: BufReader<ChildStdout>,
    siguiente_id: u32,
}

impl Editor {
    fn abrir() -> Editor {
        let mut proceso = Command::new(env!("CARGO_BIN_EXE_culebra"))
            .arg("lsp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let entrada = proceso.stdin.take().unwrap();
        let salida = BufReader::new(proceso.stdout.take().unwrap());
        let mut editor = Editor {
            proceso,
            entrada,
            salida,
            siguiente_id: 1,
        };
        let respuesta = editor.pedir("initialize", Json::objeto(vec![]));
        assert_eq!(
            respuesta
                .ruta(&["capabilities", "definitionProvider"])
                .cloned(),
            Some(Json::Booleano(true))
        );
        editor.avisar("initialized", Json::objeto(vec![]));
        editor
    }

    fn mandar(&mut self, mensaje: Json) {
        let cuerpo = mensaje.escribir();
        write!(
            self.entrada,
            "Content-Length: {}\r\n\r\n{cuerpo}",
            cuerpo.len()
        )
        .unwrap();
        self.entrada.flush().unwrap();
    }

    fn recibir(&mut self) -> Json {
        let mut largo = 0;
        loop {
            let mut linea = String::new();
            assert!(
                self.salida.read_line(&mut linea).unwrap() > 0,
                "el servidor se cerró"
            );
            let linea = linea.trim_end();
            if linea.is_empty() {
                break;
            }
            if let Some(valor) = linea.strip_prefix("Content-Length:") {
                largo = valor.trim().parse().unwrap();
            }
        }
        let mut cuerpo = vec![0; largo];
        self.salida.read_exact(&mut cuerpo).unwrap();
        json::leer(&String::from_utf8(cuerpo).unwrap()).unwrap()
    }

    fn avisar(&mut self, metodo: &str, parametros: Json) {
        self.mandar(Json::objeto(vec![
            ("jsonrpc", Json::Texto("2.0".into())),
            ("method", Json::Texto(metodo.into())),
            ("params", parametros),
        ]));
    }

    /// Manda una petición y regresa su resultado, guardando los avisos que lleguen antes.
    fn pedir(&mut self, metodo: &str, parametros: Json) -> Json {
        let id = self.siguiente_id;
        self.siguiente_id += 1;
        self.mandar(Json::objeto(vec![
            ("jsonrpc", Json::Texto("2.0".into())),
            ("id", Json::Numero(f64::from(id))),
            ("method", Json::Texto(metodo.into())),
            ("params", parametros),
        ]));
        loop {
            let mensaje = self.recibir();
            if mensaje.campo("id").and_then(Json::numero) == Some(f64::from(id)) {
                return mensaje.campo("result").cloned().unwrap_or(Json::Nulo);
            }
        }
    }

    /// Los diagnósticos que el servidor publica tras abrir o cambiar un documento: uno por
    /// archivo, en el orden en que llegan.
    fn diagnosticos(&mut self, cuantos: usize) -> Vec<(String, Vec<Json>)> {
        (0..cuantos)
            .map(|_| {
                let mensaje = self.recibir();
                assert_eq!(
                    mensaje.campo("method").and_then(Json::texto),
                    Some("textDocument/publishDiagnostics")
                );
                let uri = mensaje
                    .ruta(&["params", "uri"])
                    .and_then(Json::texto)
                    .unwrap()
                    .to_string();
                let lista = mensaje
                    .ruta(&["params", "diagnostics"])
                    .and_then(Json::lista)
                    .unwrap()
                    .to_vec();
                (uri, lista)
            })
            .collect()
    }

    fn abrir_documento(&mut self, ruta: &Path, texto: &str) {
        self.avisar(
            "textDocument/didOpen",
            Json::objeto(vec![(
                "textDocument",
                Json::objeto(vec![
                    ("uri", Json::Texto(ruta_a_uri(ruta))),
                    ("languageId", Json::Texto("culebra".into())),
                    ("version", Json::Numero(1.0)),
                    ("text", Json::Texto(texto.into())),
                ]),
            )]),
        );
    }

    fn cambiar_documento(&mut self, ruta: &Path, texto: &str) {
        self.avisar(
            "textDocument/didChange",
            Json::objeto(vec![
                (
                    "textDocument",
                    Json::objeto(vec![
                        ("uri", Json::Texto(ruta_a_uri(ruta))),
                        ("version", Json::Numero(2.0)),
                    ]),
                ),
                (
                    "contentChanges",
                    Json::Lista(vec![Json::objeto(vec![(
                        "text",
                        Json::Texto(texto.into()),
                    )])]),
                ),
            ]),
        );
    }

    fn cerrar(mut self) {
        self.pedir("shutdown", Json::Nulo);
        self.avisar("exit", Json::Nulo);
        assert!(self.proceso.wait().unwrap().success());
    }
}

fn en_posicion(ruta: &Path, linea: usize, caracter: usize) -> Json {
    Json::objeto(vec![
        (
            "textDocument",
            Json::objeto(vec![("uri", Json::Texto(ruta_a_uri(ruta)))]),
        ),
        (
            "position",
            Json::objeto(vec![
                ("line", Json::Numero(linea as f64)),
                ("character", Json::Numero(caracter as f64)),
            ]),
        ),
    ])
}

fn carpeta(nombre: &str) -> PathBuf {
    let carpeta = std::env::temp_dir().join(format!("culebra-lsp-{nombre}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&carpeta);
    fs::create_dir_all(&carpeta).unwrap();
    carpeta
}

fn linea_de(diagnostico: &Json) -> Option<f64> {
    diagnostico
        .ruta(&["range", "start", "line"])
        .and_then(Json::numero)
}

#[test]
fn marca_un_error_mientras_se_escribe_y_lo_borra_al_corregirlo() {
    let carpeta = carpeta("errores");
    let ruta = carpeta.join("principal.clb");
    let mut editor = Editor::abrir();

    editor.abrir_documento(
        &ruta,
        "función principal():\n    total = 1 + \"dos\"\n    imprimir(total)\n",
    );
    let publicados = editor.diagnosticos(1);
    assert_eq!(publicados[0].0, ruta_a_uri(&ruta));
    let [error] = publicados[0].1.as_slice() else {
        panic!("esperaba un error: {publicados:?}");
    };
    assert_eq!(linea_de(error), Some(1.0));
    assert_eq!(error.campo("source").and_then(Json::texto), Some("culebra"));

    editor.cambiar_documento(
        &ruta,
        "función principal():\n    total = 1 + 2\n    imprimir(total)\n",
    );
    let publicados = editor.diagnosticos(1);
    assert!(publicados[0].1.is_empty(), "{publicados:?}");
    editor.cerrar();
}

#[test]
fn un_error_en_un_modulo_se_marca_en_su_archivo() {
    let carpeta = carpeta("modulos");
    let principal = carpeta.join("principal.clb");
    let modulo = carpeta.join("geometria.clb");
    fs::write(
        &modulo,
        "función area(lado: Decimal) -> Decimal:\n    regresa lado * \"lado\"\n",
    )
    .unwrap();
    let mut editor = Editor::abrir();
    editor.abrir_documento(
        &principal,
        "importar geometria\n\nfunción principal():\n    imprimir(geometria.area(2.0))\n",
    );
    let mut publicados = editor.diagnosticos(2);
    publicados.sort_by(|a, b| a.0.cmp(&b.0));
    let (uri_modulo, errores_modulo) = &publicados[0];
    let (uri_principal, errores_principal) = &publicados[1];
    assert_eq!(*uri_modulo, ruta_a_uri(&modulo));
    assert_eq!(*uri_principal, ruta_a_uri(&principal));
    assert_eq!(errores_modulo.len(), 1);
    assert_eq!(linea_de(&errores_modulo[0]), Some(1.0));
    assert!(errores_principal.is_empty());

    // Abrir el módulo y corregirlo sin guardar limpia el error de los dos.
    editor.abrir_documento(&modulo, &fs::read_to_string(&modulo).unwrap());
    editor.diagnosticos(2);
    editor.cambiar_documento(
        &modulo,
        "función area(lado: Decimal) -> Decimal:\n    regresa lado * lado\n",
    );
    for (_, lista) in editor.diagnosticos(2) {
        assert!(lista.is_empty());
    }

    // Saltar de la llamada a la definición en el otro archivo.
    let destino = editor.pedir("textDocument/definition", en_posicion(&principal, 3, 24));
    assert_eq!(
        destino.campo("uri").and_then(Json::texto),
        Some(ruta_a_uri(&modulo).as_str())
    );
    assert_eq!(
        destino
            .ruta(&["range", "start", "line"])
            .and_then(Json::numero),
        Some(0.0)
    );
    editor.cerrar();
}

#[test]
fn describe_completa_y_formatea() {
    let carpeta = carpeta("ayudas");
    let ruta = carpeta.join("principal.clb");
    let texto = "usar es::mate\n\nfuncion doble(x:Entero)->Entero:\n    regresa x*2\n\nfunción principal():\n    imprimir(doble(mate.piso(2.5)))\n";
    let mut editor = Editor::abrir();
    editor.abrir_documento(&ruta, texto);
    editor.diagnosticos(1);

    let sobre_doble = editor.pedir("textDocument/hover", en_posicion(&ruta, 6, 15));
    let valor = sobre_doble
        .ruta(&["contents", "value"])
        .and_then(Json::texto)
        .unwrap();
    assert!(
        valor.contains("función doble(x: Entero) -> Entero"),
        "{valor}"
    );

    let sobre_piso = editor.pedir("textDocument/hover", en_posicion(&ruta, 6, 26));
    let valor = sobre_piso
        .ruta(&["contents", "value"])
        .and_then(Json::texto)
        .unwrap();
    assert!(valor.contains("mate.piso(x: Decimal) -> Entero"), "{valor}");

    // Después de `mate.` se ofrecen las funciones del módulo.
    let opciones = editor.pedir("textDocument/completion", en_posicion(&ruta, 6, 24));
    let nombres: Vec<&str> = opciones
        .lista()
        .unwrap()
        .iter()
        .filter_map(|o| o.campo("label").and_then(Json::texto))
        .collect();
    assert!(
        nombres.contains(&"raíz") && nombres.contains(&"piso"),
        "{nombres:?}"
    );
    assert!(!nombres.contains(&"imprimir"));

    // Al empezar una palabra se ofrecen las definiciones y las integradas.
    let opciones = editor.pedir("textDocument/completion", en_posicion(&ruta, 6, 14));
    let nombres: Vec<&str> = opciones
        .lista()
        .unwrap()
        .iter()
        .filter_map(|o| o.campo("label").and_then(Json::texto))
        .collect();
    assert!(
        nombres.contains(&"doble") && nombres.contains(&"decimal"),
        "{nombres:?}"
    );
    assert!(!nombres.contains(&"imprimir"));

    let cambios = editor.pedir(
        "textDocument/formatting",
        Json::objeto(vec![(
            "textDocument",
            Json::objeto(vec![("uri", Json::Texto(ruta_a_uri(&ruta)))]),
        )]),
    );
    let nuevo = cambios.lista().unwrap()[0]
        .campo("newText")
        .and_then(Json::texto)
        .unwrap();
    assert!(
        nuevo.contains("función doble(x: Entero) -> Entero:\n    regresa x * 2\n"),
        "{nuevo}"
    );
    editor.cerrar();
}

/// La gramática de colores conoce todas las palabras clave del léxico.
#[test]
fn la_gramatica_de_vscode_conoce_las_palabras_clave() {
    let gramatica = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("editores/vscode/syntaxes/culebra.tmLanguage.json"),
    )
    .unwrap();
    assert!(
        json::leer(&gramatica).is_some(),
        "la gramática no es JSON válido"
    );
    let lexico =
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/lexico.rs")).unwrap();
    let inicio = lexico.find("fn palabra_clave").unwrap();
    let cuerpo = &lexico[inicio..inicio + lexico[inicio..].find("\n}").unwrap()];
    let mut palabras = Vec::new();
    for linea in cuerpo.lines() {
        let Some((izquierda, _)) = linea.split_once("=>") else {
            continue;
        };
        for palabra in izquierda.split('|') {
            let palabra = palabra.trim().trim_matches('"');
            if !palabra.is_empty() && palabra.chars().all(char::is_alphabetic) {
                palabras.push(palabra.to_string());
            }
        }
    }
    assert!(palabras.len() > 15, "{palabras:?}");
    for palabra in palabras {
        // La gramática escribe las vocales con y sin acento como [oó].
        let patron = palabra.replace(['o', 'ó'], "[oó]");
        assert!(
            gramatica.contains(&palabra) || gramatica.contains(&patron),
            "la gramática no colorea '{palabra}'"
        );
    }
}

#[test]
fn los_metodos_se_describen_y_se_completan_despues_del_punto() {
    let carpeta = carpeta("metodos");
    let ruta = carpeta.join("principal.clb");
    let texto = "estructura Punto:\n    x: Decimal\n\n    función mover(yo, dx: Decimal):\n        yo.x += dx\n\nfunción principal():\n    p = Punto(1.0)\n    p.mover(2.0)\n";
    let mut editor = Editor::abrir();
    editor.abrir_documento(&ruta, texto);
    assert!(editor.diagnosticos(1)[0].1.is_empty());
    let sobre = editor.pedir("textDocument/hover", en_posicion(&ruta, 8, 7));
    let valor = sobre
        .ruta(&["contents", "value"])
        .and_then(Json::texto)
        .unwrap();
    assert!(
        valor.contains("función Punto.mover(yo: Punto, dx: Decimal)"),
        "{valor}"
    );
    let destino = editor.pedir("textDocument/definition", en_posicion(&ruta, 8, 7));
    assert_eq!(
        destino
            .ruta(&["range", "start", "line"])
            .and_then(Json::numero),
        Some(3.0)
    );
    let opciones = editor.pedir("textDocument/completion", en_posicion(&ruta, 8, 6));
    let nombres: Vec<&str> = opciones
        .lista()
        .unwrap()
        .iter()
        .filter_map(|o| o.campo("label").and_then(Json::texto))
        .collect();
    assert_eq!(nombres, ["mover"]);
    editor.cerrar();
}
