//! Revisión de nombres y tipos. Convierte el árbol del programa en la representación
//! intermedia de [`crate::ir`], o explica en español por qué el programa no tiene sentido.
//!
//! Si esta etapa aprueba un programa y rustc lo rechaza, es un error de Culebra, no del usuario.

use std::collections::{HashMap, HashSet};

use crate::ast::{self, OperadorBinario, OperadorUnario};
use crate::error::{Error, LINEAS_POR_ARCHIVO, Posicion};
use crate::ir::{self, FormaExpresion, FormaSentencia, Parte, Tipo};
use crate::sugerencias;

/// Nombres que Culebra ya usa para sus funciones integradas.
const INTEGRADAS: [&str; 11] = [
    "imprimir",
    "texto",
    "entero",
    "decimal",
    "longitud",
    "rango",
    "algo",
    "ok",
    "error",
    "leer_línea",
    "leer_linea",
];

/// Nombres de tipos que no se pueden usar para una estructura.
const TIPOS_INTEGRADOS: [&str; 11] = [
    "Entero",
    "Decimal",
    "Texto",
    "Booleano",
    "Nada",
    "Lista",
    "Diccionario",
    "Opción",
    "Opcion",
    "Resultado",
    "Tupla",
];

type Campos = Vec<(String, Tipo)>;

/// Los tipos que define el programa: estructuras y enumeraciones.
struct Definiciones {
    estructuras: HashMap<String, Campos>,
    enumeraciones: HashMap<String, Vec<(String, Campos)>>,
    /// Dónde se define cada estructura y enumeración.
    posiciones: HashMap<String, Posicion>,
}

/// "la línea 4", o "la línea 4 de geometria.clb" si la posición es de otro archivo del
/// programa (ver `LINEAS_POR_ARCHIVO`).
fn en_linea(posicion: Posicion, archivos: &[String]) -> String {
    let indice = posicion.linea / LINEAS_POR_ARCHIVO;
    let linea = posicion.linea % LINEAS_POR_ARCHIVO;
    match archivos.get(indice) {
        Some(archivo) if indice > 0 => format!("la línea {linea} de {archivo}"),
        _ => format!("la línea {linea}"),
    }
}

impl Definiciones {
    fn existe(&self, nombre: &str) -> bool {
        self.estructuras.contains_key(nombre) || self.enumeraciones.contains_key(nombre)
    }
}

pub fn revisar(programa: &ast::Programa) -> Result<ir::Programa, Error> {
    revisar_con(programa, true)
}

/// Como `revisar`, para un módulo que se importa desde Python: no necesita `principal`.
pub fn revisar_modulo(programa: &ast::Programa) -> Result<ir::Programa, Error> {
    revisar_con(programa, false)
}

/// La enumeración que trae `usar es::json`, escrita en Culebra.
const JSON: &str = "enumeración Json:
    Nulo
    Booleano(valor: Booleano)
    Numero(valor: Decimal)
    Texto(valor: Texto)
    Lista(valores: Lista[Json])
    Objeto(campos: Diccionario[Texto, Json])
";

fn revisar_con(programa: &ast::Programa, exige_principal: bool) -> Result<ir::Programa, Error> {
    let usa_json = programa.usos.iter().any(|uso| uso.ruta == ["es", "json"]);
    let mut con_json;
    let programa = if usa_json {
        con_json = programa.clone();
        let tokens = crate::lexico::analizar(JSON).expect("la enumeración Json es válida");
        let json = crate::sintactico::analizar(&tokens).expect("la enumeración Json es válida");
        con_json.enumeraciones.extend(json.enumeraciones);
        &con_json
    } else {
        programa
    };
    let definiciones = revisar_definiciones(programa)?;
    let mut modulos = HashSet::new();
    let mut externos: HashMap<String, HashMap<String, Firma>> = HashMap::new();
    let mut crates = Vec::new();
    for uso in &programa.usos {
        match uso.ruta.as_slice() {
            [rust, nombre] if rust == "rust" => {
                let firmas = firmas_externas(nombre, uso, &definiciones)?;
                if externos.insert(nombre.clone(), firmas).is_some() {
                    return Err(Error::nuevo(
                        format!("el crate {nombre} ya se trajo arriba"),
                        uso.posicion,
                    )
                    .con_ayuda("junta sus funciones bajo un solo usar"));
                }
                crates.push(ir::Crate {
                    nombre: nombre.clone(),
                    version: uso.version.clone().unwrap_or_else(|| "*".to_string()),
                    posicion: uso.posicion,
                });
            }
            ruta => {
                let ruta = ruta.join("::");
                let modulo = match ruta.as_str() {
                    "es::archivo" => "archivo",
                    "es::sistema" => "sistema",
                    "es::mate" => "mate",
                    "es::tiempo" => "tiempo",
                    "es::azar" => "azar",
                    "es::json" => "json",
                    _ => {
                        return Err(Error::nuevo(
                            format!("no existe el módulo {ruta}"),
                            uso.posicion,
                        )
                        .con_ayuda(
                            "los módulos son es::archivo, es::sistema, es::mate, es::tiempo, es::azar, es::json y los crates de Rust, como usar rust::strsim",
                        ));
                    }
                };
                if !uso.funciones.is_empty() || uso.version.is_some() {
                    return Err(Error::nuevo(
                        format!("{ruta} no lleva versión ni firmas"),
                        uso.posicion,
                    ));
                }
                modulos.insert(modulo.to_string());
            }
        }
    }

    let mut firmas: HashMap<String, Firma> = HashMap::new();
    for funcion in &programa.funciones {
        if INTEGRADAS.contains(&funcion.nombre.as_str()) {
            return Err(Error::nuevo(
                format!("'{}' ya es una función de Culebra", funcion.nombre),
                funcion.posicion,
            )
            .con_ayuda("elige otro nombre para tu función"));
        }
        if definiciones.existe(&funcion.nombre) {
            return Err(Error::nuevo(
                format!("ya existe un tipo llamado '{}'", funcion.nombre),
                funcion.posicion,
            )
            .con_ayuda("una función no puede llamarse igual que una estructura o enumeración"));
        }
        let mut parametros = Vec::new();
        let mut vistos = HashSet::new();
        for parametro in &funcion.parametros {
            if !vistos.insert(parametro.nombre.as_str()) {
                return Err(Error::nuevo(
                    format!("el parámetro '{}' está repetido", parametro.nombre),
                    parametro.posicion,
                ));
            }
            parametros.push((
                parametro.nombre.clone(),
                tipo_escrito(&parametro.tipo, &definiciones)?,
            ));
        }
        let retorno = match &funcion.retorno {
            Some(tipo) => tipo_escrito(tipo, &definiciones)?,
            None => Tipo::Nada,
        };
        let firma = Firma {
            parametros,
            retorno,
            posicion: funcion.posicion,
        };
        if let Some((estructura, metodo)) = funcion.nombre.split_once(ast::SEPARADOR_DE_METODO)
            && definiciones.estructuras[estructura]
                .iter()
                .any(|(campo, _)| campo == metodo)
        {
            return Err(Error::nuevo(
                format!("'{estructura}' ya tiene un campo llamado '{metodo}'"),
                funcion.posicion,
            )
            .con_ayuda("un método no puede llamarse igual que un campo"));
        }
        if let Some(anterior) = firmas.insert(funcion.nombre.clone(), firma) {
            let que = if funcion.nombre.contains(ast::SEPARADOR_DE_METODO) {
                "el método"
            } else {
                "la función"
            };
            return Err(Error::nuevo(
                format!("{que} '{}' ya existe", ast::nombre_visible(&funcion.nombre)),
                funcion.posicion,
            )
            .con_ayuda(format!(
                "la primera definición está en {}",
                en_linea(anterior.posicion, &programa.archivos)
            )));
        }
    }

    match firmas.get("principal") {
        None if !exige_principal => {}
        None => {
            return Err(Error::nuevo(
                "el programa no tiene función principal",
                Posicion {
                    linea: 1,
                    columna: 1,
                },
            )
            .con_ayuda("el programa empieza en función principal(): agrégala"));
        }
        Some(firma) if !firma.parametros.is_empty() || firma.retorno != Tipo::Nada => {
            return Err(Error::nuevo(
                "la función principal no recibe parámetros ni regresa valores",
                firma.posicion,
            )
            .con_ayuda("escríbela así: función principal():"));
        }
        Some(_) => {}
    }

    let modulos_importados: HashMap<String, usize> = programa.modulos.iter().cloned().collect();
    let mut constantes: HashMap<String, (ir::Expresion, Posicion)> = HashMap::new();
    for constante in &programa.constantes {
        let nombre = &constante.nombre;
        let en_mayusculas =
            nombre.chars().any(char::is_alphabetic) && nombre.chars().all(|c| !c.is_lowercase());
        if !en_mayusculas {
            return Err(Error::nuevo(
                format!("'{nombre}' está fuera de una función"),
                constante.posicion,
            )
            .con_ayuda(format!(
                "fuera de las funciones solo hay constantes, y se escriben en mayúsculas: {} = ...; si es una variable, muévela dentro de una función",
                nombre.to_uppercase()
            )));
        }
        if let Some((_, anterior)) = constantes.get(nombre) {
            return Err(Error::nuevo(
                format!("la constante '{nombre}' ya existe"),
                constante.posicion,
            )
            .con_ayuda(format!(
                "la primera definición está en {}",
                en_linea(*anterior, &programa.archivos)
            )));
        }
        if firmas.contains_key(nombre) || definiciones.existe(nombre) {
            return Err(Error::nuevo(
                format!("ya existe una función o un tipo llamado '{nombre}'"),
                constante.posicion,
            ));
        }
        if let Some(posicion) = no_constante(&constante.valor, &constantes) {
            let ayuda = if matches!(
                constante.valor,
                ast::Expresion::Lista { .. } | ast::Expresion::Diccionario { .. }
            ) {
                "una lista o un diccionario se pueden cambiar, así que no son constantes; créalo dentro de una función"
            } else {
                "usa números, textos, verdadero o falso, operaciones entre ellos y constantes definidas arriba"
            };
            return Err(Error::nuevo(
                format!("el valor de la constante '{nombre}' tiene que poder calcularse sin correr el programa"),
                posicion,
            )
            .con_ayuda(ayuda));
        }
        let mut revisor = Revisor {
            firmas: &firmas,
            definiciones: &definiciones,
            modulos: &modulos,
            externos: &externos,
            constantes: &constantes,
            modulos_importados: &modulos_importados,
            retorno: Tipo::Nada,
            ambitos: vec![HashMap::new()],
            cerradas: HashMap::new(),
            ciclos: 0,
            usa_probar: false,
            capturables: HashSet::new(),
            anonima: None,
        };
        let valor = revisor.valor(&constante.valor)?;
        if !matches!(
            valor.tipo,
            Tipo::Entero | Tipo::Decimal | Tipo::Texto | Tipo::Booleano
        ) {
            return Err(Error::nuevo(
                format!(
                    "una constante es un Entero, Decimal, Texto o Booleano, y '{nombre}' es {}",
                    valor.tipo.nombre()
                ),
                constante.posicion,
            ));
        }
        constantes.insert(nombre.clone(), (valor, constante.posicion));
    }
    let mut funciones = Vec::new();
    for funcion in &programa.funciones {
        let firma = &firmas[&funcion.nombre];
        let mut revisor = Revisor {
            firmas: &firmas,
            definiciones: &definiciones,
            modulos: &modulos,
            externos: &externos,
            constantes: &constantes,
            modulos_importados: &modulos_importados,
            retorno: firma.retorno.clone(),
            ambitos: vec![firma.parametros.iter().cloned().collect()],
            cerradas: HashMap::new(),
            ciclos: 0,
            usa_probar: false,
            capturables: capturables(funcion),
            anonima: None,
        };
        if let Some(parametro) = funcion
            .parametros
            .iter()
            .find(|p| constantes.contains_key(&p.nombre))
        {
            return Err(constante_ocupada(&parametro.nombre, parametro.posicion));
        }
        let cuerpo = revisor.bloque_sin_ambito(&funcion.cuerpo)?;
        if firma.retorno != Tipo::Nada && !siempre_regresa(&cuerpo) {
            return Err(Error::nuevo(
                format!(
                    "la función '{}' no regresa un {} en todos los caminos",
                    ast::nombre_visible(&funcion.nombre),
                    firma.retorno.nombre()
                ),
                funcion.posicion,
            )
            .con_ayuda("asegúrate de que cada camino termine con regresa; por ejemplo, agrega un regresa al final"));
        }
        funciones.push(ir::Funcion {
            nombre: funcion.nombre.clone(),
            parametros: firma.parametros.clone(),
            retorno: firma.retorno.clone(),
            cuerpo,
            usa_probar: revisor.usa_probar,
            prestados: vec![false; firma.parametros.len()],
        });
    }

    let estructuras = programa
        .estructuras
        .iter()
        .map(|estructura| ir::Estructura {
            nombre: estructura.nombre.clone(),
            campos: definiciones.estructuras[&estructura.nombre].clone(),
        })
        .collect();
    let enumeraciones = programa
        .enumeraciones
        .iter()
        .map(|enumeracion| ir::Enumeracion {
            nombre: enumeracion.nombre.clone(),
            variantes: definiciones.enumeraciones[&enumeracion.nombre].clone(),
        })
        .collect();
    Ok(ir::Programa {
        crates,
        usa_json,
        archivos: programa.archivos.clone(),
        estructuras,
        enumeraciones,
        funciones,
    })
}

/// Revisa estructuras y enumeraciones en dos pasos: primero los nombres, para que un campo
/// pueda usar un tipo definido más abajo (o el mismo tipo), y después los campos.
fn revisar_definiciones(programa: &ast::Programa) -> Result<Definiciones, Error> {
    let mut definiciones = Definiciones {
        estructuras: HashMap::new(),
        enumeraciones: HashMap::new(),
        posiciones: HashMap::new(),
    };
    let mut posiciones: HashMap<&str, Posicion> = HashMap::new();
    let nombres = programa
        .estructuras
        .iter()
        .map(|e| (e.nombre.as_str(), e.posicion, true))
        .chain(
            programa
                .enumeraciones
                .iter()
                .map(|e| (e.nombre.as_str(), e.posicion, false)),
        );
    for (nombre, posicion, es_estructura) in nombres {
        if TIPOS_INTEGRADOS.contains(&nombre) || INTEGRADAS.contains(&nombre) {
            return Err(
                Error::nuevo(format!("'{nombre}' ya es un nombre de Culebra"), posicion)
                    .con_ayuda("elige otro nombre para tu tipo"),
            );
        }
        if let Some(anterior) = posiciones.insert(nombre, posicion) {
            return Err(
                Error::nuevo(format!("el tipo '{nombre}' ya existe"), posicion).con_ayuda(format!(
                    "la primera definición está en {}",
                    en_linea(anterior, &programa.archivos)
                )),
            );
        }
        if es_estructura {
            definiciones
                .estructuras
                .insert(nombre.to_string(), Vec::new());
        } else {
            definiciones
                .enumeraciones
                .insert(nombre.to_string(), Vec::new());
        }
    }
    for estructura in &programa.estructuras {
        let campos = campos_tipados(&estructura.campos, &definiciones)?;
        definiciones
            .estructuras
            .insert(estructura.nombre.clone(), campos);
    }
    for enumeracion in &programa.enumeraciones {
        let mut variantes = Vec::new();
        let mut vistas = HashSet::new();
        for variante in &enumeracion.variantes {
            if !vistas.insert(variante.nombre.as_str()) {
                return Err(Error::nuevo(
                    format!("la variante '{}' está repetida", variante.nombre),
                    variante.posicion,
                ));
            }
            variantes.push((
                variante.nombre.clone(),
                campos_tipados(&variante.campos, &definiciones)?,
            ));
        }
        definiciones
            .enumeraciones
            .insert(enumeracion.nombre.clone(), variantes);
    }
    definiciones.posiciones = posiciones
        .into_iter()
        .map(|(nombre, posicion)| (nombre.to_string(), posicion))
        .collect();
    Ok(definiciones)
}

fn campos_tipados(campos: &[ast::Parametro], definiciones: &Definiciones) -> Result<Campos, Error> {
    let mut tipados = Vec::new();
    let mut vistos = HashSet::new();
    for campo in campos {
        if !vistos.insert(campo.nombre.as_str()) {
            return Err(Error::nuevo(
                format!("el campo '{}' está repetido", campo.nombre),
                campo.posicion,
            ));
        }
        let tipo = tipo_escrito(&campo.tipo, definiciones)?;
        // Las estructuras se comparan y se muestran, y una función no se puede ni lo uno ni
        // lo otro.
        if contiene_funcion(&tipo) {
            return Err(Error::nuevo(
                format!(
                    "el campo '{}' no puede ser una Función todavía",
                    campo.nombre
                ),
                campo.tipo.posicion,
            )
            .con_ayuda("pasa la función como parámetro a quien la necesite"));
        }
        tipados.push((campo.nombre.clone(), tipo));
    }
    Ok(tipados)
}

struct Firma {
    parametros: Vec<(String, Tipo)>,
    retorno: Tipo,
    posicion: Posicion,
}

struct Revisor<'a> {
    firmas: &'a HashMap<String, Firma>,
    /// Los módulos importados, con el número de su archivo.
    modulos_importados: &'a HashMap<String, usize>,
    definiciones: &'a Definiciones,
    /// Los módulos traídos con `usar`.
    modulos: &'a HashSet<String>,
    /// Los crates de Rust, con las firmas de sus funciones.
    externos: &'a HashMap<String, HashMap<String, Firma>>,
    /// Las constantes del nivel superior, ya revisadas: cada uso se reemplaza por su valor.
    constantes: &'a HashMap<String, (ir::Expresion, Posicion)>,
    retorno: Tipo,
    /// Variables visibles, del ámbito más externo (los parámetros) al más interno.
    ambitos: Vec<HashMap<String, Tipo>>,
    /// Variables que existieron en un bloque que ya se cerró, para explicar mejor el error
    /// cuando alguien las usa fuera de él.
    cerradas: HashMap<String, Tipo>,
    ciclos: usize,
    usa_probar: bool,
    /// Las variables que una función anónima puede capturar: las que nunca cambian (ver
    /// `capturables`).
    capturables: HashSet<String>,
    /// La función anónima que se está revisando, si hay una.
    anonima: Option<EnAnonima>,
}

/// Una función anónima a medio revisar.
struct EnAnonima {
    /// El ámbito donde están sus parámetros; los de más afuera son capturas.
    ambito: usize,
    /// Cada variable capturada: su nombre dentro de la función y el valor que se copia.
    capturas: Vec<(String, ir::Expresion)>,
}

/// El nombre de un parámetro o de una captura dentro de una función anónima.
fn nombre_en_anonima(nombre: &str) -> String {
    format!("{nombre}·f")
}

impl Revisor<'_> {
    fn bloque(&mut self, sentencias: &[ast::Sentencia]) -> Result<Vec<ir::Sentencia>, Error> {
        self.ambitos.push(HashMap::new());
        let resultado = self.bloque_sin_ambito(sentencias);
        if let Some(ambito) = self.ambitos.pop() {
            self.cerradas.extend(ambito);
        }
        resultado
    }

    fn bloque_sin_ambito(
        &mut self,
        sentencias: &[ast::Sentencia],
    ) -> Result<Vec<ir::Sentencia>, Error> {
        let mut revisadas = Vec::new();
        for sentencia in sentencias {
            match sentencia {
                ast::Sentencia::Desempacar {
                    nombres,
                    valor,
                    posicion,
                } => revisadas.extend(self.desempacar(nombres, valor, *posicion)?),
                otra => revisadas.push(self.sentencia(otra)?),
            }
        }
        Ok(revisadas)
    }

    /// `a, b = valor` se vuelve `tupla·L·C = valor`, `a = tupla·L·C[0]`, `b = tupla·L·C[1]`,
    /// así que `a, b = b, a` intercambia como en Python. El punto medio no se puede escribir
    /// en Culebra, así que la variable de en medio no choca con ninguna del programa.
    fn desempacar(
        &mut self,
        nombres: &[String],
        valor: &ast::Expresion,
        posicion: Posicion,
    ) -> Result<Vec<ir::Sentencia>, Error> {
        let valor_ir = self.valor(valor)?;
        let Tipo::Tupla(elementos) = &valor_ir.tipo else {
            return Err(Error::nuevo(
                format!(
                    "para repartir un valor en {} variables tiene que ser una tupla, y es {}",
                    nombres.len(),
                    valor_ir.tipo.nombre()
                ),
                valor.posicion(),
            ));
        };
        if elementos.len() != nombres.len() {
            return Err(Error::nuevo(
                format!(
                    "la tupla tiene {} elementos y hay {} variables",
                    elementos.len(),
                    nombres.len()
                ),
                posicion,
            )
            .con_ayuda("escribe una variable por elemento; usa _ para los que no necesitas"));
        }
        for (i, nombre) in nombres.iter().enumerate() {
            if nombre != "_" && nombres[..i].contains(nombre) {
                return Err(Error::nuevo(
                    format!("'{nombre}' aparece dos veces"),
                    posicion,
                ));
            }
        }
        let intermedia = format!("tupla·{}·{}", posicion.linea, posicion.columna);
        self.declarar(&intermedia, valor_ir.tipo.clone());
        let linea = posicion.linea;
        let mut sentencias = vec![ir::Sentencia {
            linea,
            forma: FormaSentencia::Declarar {
                nombre: intermedia.clone(),
                tipo: valor_ir.tipo.clone(),
                valor: valor_ir,
            },
        }];
        for (indice, nombre) in nombres.iter().enumerate() {
            if nombre == "_" {
                continue;
            }
            let elemento = ast::Expresion::Indice {
                objeto: Box::new(ast::Expresion::Variable {
                    nombre: intermedia.clone(),
                    posicion,
                }),
                indice: Box::new(ast::Expresion::Entero {
                    valor: indice as i64,
                    posicion,
                }),
                posicion,
            };
            let forma = self.asignacion(nombre, None, None, &elemento, posicion)?;
            sentencias.push(ir::Sentencia { linea, forma });
        }
        Ok(sentencias)
    }

    /// Un bloque de ciclo con sus variables ya declaradas.
    fn bloque_de_ciclo(
        &mut self,
        variables: Vec<(String, Tipo)>,
        cuerpo: &[ast::Sentencia],
    ) -> Result<Vec<ir::Sentencia>, Error> {
        self.ciclos += 1;
        let cuerpo = self.bloque_con(variables, cuerpo);
        self.ciclos -= 1;
        cuerpo
    }

    /// Un bloque con algunas variables ya declaradas al entrar.
    fn bloque_con(
        &mut self,
        variables: Vec<(String, Tipo)>,
        cuerpo: &[ast::Sentencia],
    ) -> Result<Vec<ir::Sentencia>, Error> {
        self.ambitos.push(variables.into_iter().collect());
        let cuerpo = self.bloque_sin_ambito(cuerpo);
        if let Some(ambito) = self.ambitos.pop() {
            self.cerradas.extend(ambito);
        }
        cuerpo
    }

    fn coincidir(
        &mut self,
        valor: &ast::Expresion,
        casos: &[ast::Caso],
        posicion: Posicion,
    ) -> Result<FormaSentencia, Error> {
        let valor = self.valor(valor)?;
        let tipo = valor.tipo.clone();
        // Lo que ya cubren los casos anteriores, para detectar casos que nunca se alcanzan.
        let mut cubiertos: Vec<String> = Vec::new();
        let mut comodin: Option<Posicion> = None;
        let mut revisados = Vec::new();
        for caso in casos {
            if let Some(linea) = comodin {
                return Err(
                    Error::nuevo("este caso nunca se alcanza", caso.posicion).con_ayuda(format!(
                        "el caso _ de la línea {} ya cubre todo; ponlo al final",
                        linea.linea
                    )),
                );
            }
            let (patron, variables, clave) = self.patron(&caso.patron, &tipo, caso.posicion)?;
            if let Some(clave) = clave {
                if cubiertos.contains(&clave) {
                    return Err(Error::nuevo("este caso nunca se alcanza", caso.posicion)
                        .con_ayuda("un caso anterior ya cubre el mismo valor"));
                }
                cubiertos.push(clave);
            } else {
                comodin = Some(caso.posicion);
            }
            let cuerpo = self.bloque_con(variables, &caso.cuerpo)?;
            revisados.push((patron, cuerpo));
        }
        if comodin.is_none() {
            let todos: Vec<String> = match &tipo {
                Tipo::Enumeracion(nombre) => self.definiciones.enumeraciones[nombre]
                    .iter()
                    .map(|(variante, _)| variante.clone())
                    .collect(),
                Tipo::Opcion(_) => vec!["algo".to_string(), "nada".to_string()],
                Tipo::Resultado(..) => vec!["ok".to_string(), "error".to_string()],
                Tipo::Booleano => vec!["verdadero".to_string(), "falso".to_string()],
                _ => vec![],
            };
            let faltan: Vec<&String> = todos.iter().filter(|v| !cubiertos.contains(v)).collect();
            if todos.is_empty() || !faltan.is_empty() {
                let ayuda = if faltan.is_empty() {
                    "agrega caso _: al final para todos los demás valores".to_string()
                } else {
                    let faltan: Vec<&str> = faltan.iter().map(|v| v.as_str()).collect();
                    format!(
                        "faltan los casos: {}; o agrega caso _: al final",
                        faltan.join(", ")
                    )
                };
                return Err(Error::nuevo(
                    format!(
                        "este coincidir no cubre todos los valores de {}",
                        tipo.nombre()
                    ),
                    posicion,
                )
                .con_ayuda(ayuda));
            }
        }
        Ok(FormaSentencia::Coincidir {
            valor,
            casos: revisados,
        })
    }

    /// Revisa un patrón contra el tipo del valor. Devuelve el patrón revisado, las variables
    /// que declara y una clave que identifica lo que cubre (`None` para `_`).
    #[allow(clippy::type_complexity)]
    fn patron(
        &mut self,
        patron: &ast::Patron,
        tipo: &Tipo,
        posicion: Posicion,
    ) -> Result<(ir::Patron, Vec<(String, Tipo)>, Option<String>), Error> {
        match patron {
            ast::Patron::Comodin => Ok((ir::Patron::Comodin, vec![], None)),
            ast::Patron::Literal(literal) => {
                if !matches!(
                    tipo,
                    Tipo::Entero | Tipo::Decimal | Tipo::Texto | Tipo::Booleano
                ) {
                    return Err(Error::nuevo(
                        format!("un {} no se compara con un valor en un caso", tipo.nombre()),
                        posicion,
                    )
                    .con_ayuda("usa sus variantes, por ejemplo: caso algo(x):"));
                }
                let valor = self.valor(literal)?;
                let valor = convertir(valor, tipo).map_err(|valor| {
                    Error::nuevo(
                        format!(
                            "este caso es {} y el valor del coincidir es {}",
                            valor.tipo.nombre(),
                            tipo.nombre()
                        ),
                        literal.posicion(),
                    )
                })?;
                let clave = match &valor.forma {
                    FormaExpresion::Booleano(true) => "verdadero".to_string(),
                    FormaExpresion::Booleano(false) => "falso".to_string(),
                    otra => format!("{otra:?}"),
                };
                Ok((ir::Patron::Literal(valor), vec![], Some(clave)))
            }
            ast::Patron::Nada => {
                if !matches!(tipo, Tipo::Opcion(_)) {
                    return Err(Error::nuevo(
                        format!(
                            "caso nada solo sirve con una Opción, y esto es {}",
                            tipo.nombre()
                        ),
                        posicion,
                    ));
                }
                Ok((
                    ir::Patron::Variante {
                        variante: "nada".to_string(),
                        enlaces: vec![],
                    },
                    vec![],
                    Some("nada".to_string()),
                ))
            }
            ast::Patron::Variante { nombre, enlaces } => {
                let campos: Vec<(String, Tipo)> = match (tipo, nombre.as_str()) {
                    (Tipo::Enumeracion(enumeracion), variante) => {
                        let variantes = &self.definiciones.enumeraciones[enumeracion];
                        let Some((_, campos)) = variantes.iter().find(|(v, _)| v == variante)
                        else {
                            let nombres: Vec<&str> =
                                variantes.iter().map(|(v, _)| v.as_str()).collect();
                            return Err(Error::nuevo(
                                format!("{enumeracion} no tiene la variante '{variante}'"),
                                posicion,
                            )
                            .con_ayuda(format!("sus variantes son: {}", nombres.join(", "))));
                        };
                        campos.clone()
                    }
                    (Tipo::Opcion(valor), "algo") => vec![("valor".to_string(), (**valor).clone())],
                    (Tipo::Resultado(valor, _), "ok") => {
                        vec![("valor".to_string(), (**valor).clone())]
                    }
                    (Tipo::Resultado(_, error), "error") => {
                        vec![("error".to_string(), (**error).clone())]
                    }
                    (Tipo::Opcion(_), _) => {
                        return Err(Error::nuevo(
                            format!("una Opción es algo(...) o nada, no '{nombre}'"),
                            posicion,
                        ));
                    }
                    (Tipo::Resultado(..), _) => {
                        return Err(Error::nuevo(
                            format!("un Resultado es ok(...) o error(...), no '{nombre}'"),
                            posicion,
                        ));
                    }
                    (otro, _) => {
                        return Err(Error::nuevo(
                            format!(
                                "en un coincidir sobre un {} los casos son valores o _",
                                otro.nombre()
                            ),
                            posicion,
                        )
                        .con_ayuda("por ejemplo: caso 1: o caso \"hola\":"));
                    }
                };
                // `caso Circulo:` ignora todos los datos de la variante.
                let enlaces: Vec<Option<String>> = if enlaces.is_empty() {
                    vec![None; campos.len()]
                } else {
                    enlaces.clone()
                };
                if enlaces.len() != campos.len() {
                    return Err(Error::nuevo(
                        format!(
                            "'{nombre}' tiene {} dato{} y el caso nombra {}",
                            campos.len(),
                            if campos.len() == 1 { "" } else { "s" },
                            enlaces.len()
                        ),
                        posicion,
                    )
                    .con_ayuda("nombra cada dato, o usa _ para los que no te interesan"));
                }
                let mut variables = Vec::new();
                let mut revisados = Vec::new();
                for (enlace, (_, tipo_campo)) in enlaces.iter().zip(&campos) {
                    match enlace {
                        Some(variable) => {
                            if variables
                                .iter()
                                .any(|(v, _): &(String, Tipo)| v == variable)
                            {
                                return Err(Error::nuevo(
                                    format!("el nombre '{variable}' se repite en este caso"),
                                    posicion,
                                ));
                            }
                            variables.push((variable.clone(), tipo_campo.clone()));
                            revisados.push(Some((variable.clone(), tipo_campo.clone())));
                        }
                        None => revisados.push(None),
                    }
                }
                Ok((
                    ir::Patron::Variante {
                        variante: nombre.clone(),
                        enlaces: revisados,
                    },
                    variables,
                    Some(nombre.clone()),
                ))
            }
        }
    }

    fn sentencia(&mut self, sentencia: &ast::Sentencia) -> Result<ir::Sentencia, Error> {
        let linea = sentencia.posicion().linea;
        let forma = match sentencia {
            ast::Sentencia::Desempacar { .. } => {
                unreachable!("bloque_sin_ambito reparte las tuplas en varias sentencias")
            }
            ast::Sentencia::Expresion(expresion) => {
                if !matches!(
                    expresion,
                    ast::Expresion::Llamada { .. } | ast::Expresion::Metodo { .. }
                ) {
                    return Err(Error::nuevo("este valor no se usa", expresion.posicion())
                        .con_ayuda("para mostrarlo en pantalla, usa imprimir(...); para guardarlo, asígnalo a una variable"));
                }
                FormaSentencia::Expresion(self.expresion(expresion)?)
            }
            ast::Sentencia::Asignacion {
                destino,
                tipo,
                operador,
                valor,
                posicion,
            } => match destino.as_ref() {
                ast::Destino::Variable(nombre) => {
                    self.asignacion(nombre, tipo.as_ref(), *operador, valor, *posicion)?
                }
                ast::Destino::Indice { objeto, indice } => {
                    self.asignar_indice(objeto, indice, *operador, valor, *posicion)?
                }
                ast::Destino::Campo { objeto, campo } => {
                    self.asignar_campo(objeto, campo, *operador, valor, *posicion)?
                }
            },
            ast::Sentencia::Si { ramas, sino, .. } => {
                let ramas = ramas
                    .iter()
                    .map(|(condicion, cuerpo)| {
                        Ok((self.condicion(condicion)?, self.bloque(cuerpo)?))
                    })
                    .collect::<Result<_, Error>>()?;
                let sino = sino
                    .as_ref()
                    .map(|cuerpo| self.bloque(cuerpo))
                    .transpose()?;
                FormaSentencia::Si { ramas, sino }
            }
            ast::Sentencia::Mientras {
                condicion, cuerpo, ..
            } => {
                let condicion = self.condicion(condicion)?;
                self.ciclos += 1;
                let cuerpo = self.bloque(cuerpo);
                self.ciclos -= 1;
                FormaSentencia::Mientras {
                    condicion,
                    cuerpo: cuerpo?,
                }
            }
            ast::Sentencia::Para {
                variables,
                iterable,
                cuerpo,
                en_secuencia,
                ..
            } => self.para(variables, iterable, cuerpo, *en_secuencia)?,
            ast::Sentencia::Regresa { valor, posicion } => {
                self.regresa(valor.as_ref(), *posicion)?
            }
            ast::Sentencia::Coincidir {
                valor,
                casos,
                posicion,
            } => self.coincidir(valor, casos, *posicion)?,
            ast::Sentencia::Romper(posicion) | ast::Sentencia::Continuar(posicion) => {
                let es_romper = matches!(sentencia, ast::Sentencia::Romper(_));
                if self.ciclos == 0 {
                    let palabra = if es_romper { "romper" } else { "continuar" };
                    return Err(Error::nuevo(
                        format!("{palabra} solo se puede usar dentro de un mientras o un para"),
                        *posicion,
                    )
                    .con_ayuda("para terminar la función antes usa regresa"));
                }
                if es_romper {
                    FormaSentencia::Romper
                } else {
                    FormaSentencia::Continuar
                }
            }
        };
        Ok(ir::Sentencia { linea, forma })
    }

    fn asignacion(
        &mut self,
        nombre: &str,
        escrito: Option<&ast::TipoEscrito>,
        operador: Option<OperadorBinario>,
        valor: &ast::Expresion,
        posicion: Posicion,
    ) -> Result<FormaSentencia, Error> {
        if self.constantes.contains_key(nombre) {
            return Err(constante_ocupada(nombre, posicion));
        }
        let mut actual = self.buscar(nombre);
        if let Some(escrito) = escrito {
            let tipo = tipo_escrito(escrito, self.definiciones)?;
            match &actual {
                Some(existente) if *existente != tipo => {
                    return Err(Error::nuevo(
                        format!(
                            "la variable '{nombre}' ya existe y es {}, no {}",
                            existente.nombre(),
                            tipo.nombre()
                        ),
                        escrito.posicion,
                    ));
                }
                Some(_) => {}
                None => {
                    let valor = self.valor_con(valor, Some(&tipo))?;
                    let valor = convertir(valor, &tipo).map_err(|valor| {
                        Error::nuevo(
                            format!(
                                "la variable '{nombre}' es {} y le quieres guardar un {}",
                                tipo.nombre(),
                                valor.tipo.nombre()
                            ),
                            posicion,
                        )
                    })?;
                    self.declarar(nombre, tipo.clone());
                    return Ok(FormaSentencia::Declarar {
                        nombre: nombre.to_string(),
                        tipo,
                        valor,
                    });
                }
            }
            actual = Some(tipo);
        }
        let valor = match operador {
            None => self.valor_con(valor, actual.as_ref())?,
            Some(operador) => {
                if actual.is_none() {
                    return Err(Error::nuevo(
                        format!("la variable '{nombre}' no existe todavía"),
                        posicion,
                    )
                    .con_ayuda(format!(
                        "dale un valor inicial antes, por ejemplo {nombre} = 0"
                    )));
                }
                let combinada = ast::Expresion::Binaria {
                    operador,
                    izquierda: Box::new(ast::Expresion::Variable {
                        nombre: nombre.to_string(),
                        posicion,
                    }),
                    derecha: Box::new(valor.clone()),
                    posicion,
                };
                self.valor(&combinada)?
            }
        };

        match actual {
            Some(tipo) => {
                let valor = convertir(valor, &tipo).map_err(|valor| {
                    Error::nuevo(
                        format!(
                            "la variable '{nombre}' es {} y le quieres guardar un {}",
                            tipo.nombre(),
                            valor.tipo.nombre()
                        ),
                        posicion,
                    )
                    .con_ayuda(ayuda_de_conversion(&tipo, &valor.tipo))
                })?;
                Ok(FormaSentencia::Asignar {
                    nombre: nombre.to_string(),
                    valor,
                })
            }
            None => {
                let tipo = valor.tipo.clone();
                self.declarar(nombre, tipo.clone());
                Ok(FormaSentencia::Declarar {
                    nombre: nombre.to_string(),
                    tipo,
                    valor,
                })
            }
        }
    }

    /// El valor que se guarda en un elemento o campo de tipo `tipo`. Con un operador
    /// (`+=`), combina el valor anterior con el nuevo.
    fn valor_a_guardar(
        &mut self,
        tipo: &Tipo,
        operador: Option<OperadorBinario>,
        valor: &ast::Expresion,
        posicion: Posicion,
        donde: &str,
    ) -> Result<ir::Expresion, Error> {
        let valor = match operador {
            None => self.valor_con(valor, Some(tipo))?,
            Some(operador) => {
                let derecha = self.valor(valor)?;
                let actual = ir::Expresion {
                    tipo: tipo.clone(),
                    forma: FormaExpresion::Actual,
                };
                binaria(operador, actual, derecha, posicion)?
            }
        };
        convertir(valor, tipo).map_err(|valor| {
            Error::nuevo(
                format!(
                    "{donde} es {} y le quieres guardar un {}",
                    tipo.nombre(),
                    valor.tipo.nombre()
                ),
                posicion,
            )
        })
    }

    fn asignar_indice(
        &mut self,
        objeto: &ast::Expresion,
        indice: &ast::Expresion,
        operador: Option<OperadorBinario>,
        valor: &ast::Expresion,
        posicion: Posicion,
    ) -> Result<FormaSentencia, Error> {
        let objeto_ir = self.valor(objeto)?;
        if let Tipo::Diccionario(clave, valor_tipo) = &objeto_ir.tipo {
            let clave = self.clave(indice, clave)?;
            let valor_tipo = (**valor_tipo).clone();
            let valor = self.valor_a_guardar(
                &valor_tipo,
                operador,
                valor,
                posicion,
                "cada valor del diccionario",
            )?;
            return Ok(FormaSentencia::AsignarIndice {
                objeto: objeto_ir,
                indice: clave,
                valor,
            });
        }
        let elemento = match &objeto_ir.tipo {
            Tipo::Lista(elemento) => (**elemento).clone(),
            Tipo::Texto => {
                return Err(Error::nuevo(
                    "un Texto no se puede cambiar letra por letra",
                    posicion,
                )
                .con_ayuda("crea un Texto nuevo, por ejemplo con reemplazar(...) o uniendo partes con +"));
            }
            otro => {
                return Err(Error::nuevo(
                    format!("un {} no tiene elementos para asignar", otro.nombre()),
                    objeto.posicion(),
                ));
            }
        };
        let indice = self.indice(indice)?;
        let valor = self.valor_a_guardar(
            &elemento,
            operador,
            valor,
            posicion,
            "cada elemento de la lista",
        )?;
        Ok(FormaSentencia::AsignarIndice {
            objeto: objeto_ir,
            indice,
            valor,
        })
    }

    fn asignar_campo(
        &mut self,
        objeto: &ast::Expresion,
        campo: &str,
        operador: Option<OperadorBinario>,
        valor: &ast::Expresion,
        posicion: Posicion,
    ) -> Result<FormaSentencia, Error> {
        let objeto_ir = self.valor(objeto)?;
        let tipo = self.tipo_de_campo(&objeto_ir.tipo, campo, posicion)?;
        let valor = self.valor_a_guardar(
            &tipo,
            operador,
            valor,
            posicion,
            &format!("el campo '{campo}'"),
        )?;
        Ok(FormaSentencia::AsignarCampo {
            objeto: objeto_ir,
            campo: campo.to_string(),
            valor,
        })
    }

    fn para(
        &mut self,
        variables: &[String],
        iterable: &ast::Expresion,
        cuerpo: &[ast::Sentencia],
        en_secuencia: bool,
    ) -> Result<FormaSentencia, Error> {
        if let ast::Expresion::Llamada {
            nombre,
            argumentos,
            posicion,
        } = iterable
            && nombre == "rango"
        {
            let (inicio, fin, paso) = self.argumentos_de_rango(argumentos, *posicion)?;
            let [variable] = variables else {
                return Err(Error::nuevo(
                    "un rango se recorre con una sola variable",
                    *posicion,
                ));
            };
            let cuerpo = self.bloque_de_ciclo(vec![(variable.clone(), Tipo::Entero)], cuerpo)?;
            return Ok(FormaSentencia::Para {
                variable: variable.clone(),
                inicio,
                fin,
                paso,
                cuerpo,
                en_secuencia,
            });
        }
        let coleccion = self.valor(iterable)?;
        let declaradas = variables_de_recorrido(&coleccion.tipo, variables, iterable.posicion())?;
        let cuerpo = self.bloque_de_ciclo(declaradas, cuerpo)?;
        Ok(FormaSentencia::ParaEn {
            variables: variables.to_vec(),
            coleccion,
            cuerpo,
        })
    }

    #[allow(clippy::type_complexity)]
    fn argumentos_de_rango(
        &mut self,
        argumentos: &[ast::Argumento],
        posicion: Posicion,
    ) -> Result<(ir::Expresion, ir::Expresion, Option<ir::Expresion>), Error> {
        let mut valores = Vec::new();
        for argumento in sin_nombres("rango", argumentos)? {
            let valor = self.valor(argumento)?;
            if valor.tipo != Tipo::Entero {
                return Err(Error::nuevo(
                    format!(
                        "rango necesita Enteros y recibió un {}",
                        valor.tipo.nombre()
                    ),
                    argumento.posicion(),
                ));
            }
            valores.push(valor);
        }
        let cero = || ir::Expresion {
            tipo: Tipo::Entero,
            forma: FormaExpresion::Entero(0),
        };
        let mut valores = valores.into_iter();
        let (inicio, fin, paso) = match argumentos.len() {
            1 => (cero(), valores.next(), None),
            2 | 3 => (
                valores.next().unwrap_or_else(cero),
                valores.next(),
                valores.next(),
            ),
            n => {
                return Err(Error::nuevo(
                    format!("rango recibe de 1 a 3 argumentos y le diste {n}"),
                    posicion,
                ));
            }
        };
        Ok((inicio, fin.unwrap_or_else(cero), paso))
    }

    fn comprension(
        &mut self,
        elemento: &ast::Expresion,
        variables: &[String],
        coleccion: &ast::Expresion,
        condicion: Option<&ast::Expresion>,
    ) -> Result<ir::Expresion, Error> {
        let (fuente, declaradas) = match coleccion {
            ast::Expresion::Llamada {
                nombre,
                argumentos,
                posicion,
            } if nombre == "rango" => {
                let (inicio, fin, paso) = self.argumentos_de_rango(argumentos, *posicion)?;
                let [variable] = variables else {
                    return Err(Error::nuevo(
                        "un rango se recorre con una sola variable",
                        *posicion,
                    ));
                };
                (
                    ir::Fuente::Rango { inicio, fin, paso },
                    vec![(variable.clone(), Tipo::Entero)],
                )
            }
            _ => {
                let valor = self.valor(coleccion)?;
                let declaradas =
                    variables_de_recorrido(&valor.tipo, variables, coleccion.posicion())?;
                (ir::Fuente::Coleccion(valor), declaradas)
            }
        };
        self.ambitos.push(declaradas.into_iter().collect());
        let resultado = (|| {
            let condicion = match condicion {
                Some(condicion) => Some(Box::new(self.condicion(condicion)?)),
                None => None,
            };
            let elemento = self.valor(elemento)?;
            Ok::<_, Error>((elemento, condicion))
        })();
        self.ambitos.pop();
        let (elemento, condicion) = resultado?;
        Ok(ir::Expresion {
            tipo: Tipo::Lista(Box::new(elemento.tipo.clone())),
            forma: FormaExpresion::Comprension {
                elemento: Box::new(elemento),
                variables: variables.to_vec(),
                fuente: Box::new(fuente),
                condicion,
            },
        })
    }

    fn regresa(
        &mut self,
        valor: Option<&ast::Expresion>,
        posicion: Posicion,
    ) -> Result<FormaSentencia, Error> {
        match (valor, self.retorno.clone()) {
            (None, Tipo::Nada) => Ok(FormaSentencia::Regresa(None)),
            (None, tipo) => Err(Error::nuevo(
                format!("esta función debe regresar un {}", tipo.nombre()),
                posicion,
            )
            .con_ayuda("escribe el valor después de regresa")),
            (Some(valor), Tipo::Nada) => Err(Error::nuevo(
                "esta función no declara que regresa un valor",
                valor.posicion(),
            )
            .con_ayuda("agrega el tipo en la firma, por ejemplo: función nombre() -> Entero:")),
            (Some(valor), tipo) => {
                let posicion_valor = valor.posicion();
                let valor = self.valor_con(valor, Some(&tipo))?;
                let valor = convertir(valor, &tipo).map_err(|valor| {
                    Error::nuevo(
                        format!(
                            "esta función regresa un {} y aquí regresas un {}",
                            tipo.nombre(),
                            valor.tipo.nombre()
                        ),
                        posicion_valor,
                    )
                })?;
                Ok(FormaSentencia::Regresa(Some(valor)))
            }
        }
    }

    fn condicion(&mut self, expresion: &ast::Expresion) -> Result<ir::Expresion, Error> {
        let valor = self.valor(expresion)?;
        if valor.tipo != Tipo::Booleano {
            return Err(Error::nuevo(
                format!(
                    "una condición debe ser Booleano y esta es {}",
                    valor.tipo.nombre()
                ),
                expresion.posicion(),
            )
            .con_ayuda("compara el valor, por ejemplo: x != 0"));
        }
        Ok(valor)
    }

    fn indice(&mut self, indice: &ast::Expresion) -> Result<ir::Expresion, Error> {
        let valor = self.valor(indice)?;
        if valor.tipo != Tipo::Entero {
            return Err(Error::nuevo(
                format!(
                    "un índice debe ser Entero y este es {}",
                    valor.tipo.nombre()
                ),
                indice.posicion(),
            ));
        }
        Ok(valor)
    }

    fn clave(&mut self, clave: &ast::Expresion, tipo: &Tipo) -> Result<ir::Expresion, Error> {
        let valor = self.valor_con(clave, Some(tipo))?;
        convertir(valor, tipo).map_err(|valor| {
            Error::nuevo(
                format!(
                    "las claves de este diccionario son {} y esta es {}",
                    tipo.nombre(),
                    valor.tipo.nombre()
                ),
                clave.posicion(),
            )
        })
    }

    fn diccionario(
        &mut self,
        pares: &[(ast::Expresion, ast::Expresion)],
        posicion: Posicion,
        esperado: Option<&Tipo>,
    ) -> Result<ir::Expresion, Error> {
        let (clave_esperada, valor_esperado) = match esperado {
            Some(Tipo::Diccionario(clave, valor)) => {
                (Some((**clave).clone()), Some((**valor).clone()))
            }
            _ => (None, None),
        };
        if pares.is_empty() {
            let (Some(clave), Some(valor)) = (clave_esperada, valor_esperado) else {
                return Err(Error::nuevo("no sé de qué tipo es este diccionario vacío", posicion)
                    .con_ayuda("créalo con su tipo, por ejemplo: conteos = Diccionario[Texto, Entero]()"));
            };
            return Ok(ir::Expresion {
                tipo: Tipo::Diccionario(Box::new(clave), Box::new(valor)),
                forma: FormaExpresion::Diccionario(Vec::new()),
            });
        }
        let mut claves = Vec::new();
        let mut valores = Vec::new();
        for (clave, valor) in pares {
            claves.push(self.valor_con(clave, clave_esperada.as_ref())?);
            valores.push(self.valor_con(valor, valor_esperado.as_ref())?);
        }
        let comun = |valores: &[ir::Expresion], esperado: Option<Tipo>| match esperado {
            Some(tipo) => tipo,
            None if valores.iter().all(|v| v.tipo.es_numero())
                && valores.iter().any(|v| v.tipo == Tipo::Decimal) =>
            {
                Tipo::Decimal
            }
            None => valores[0].tipo.clone(),
        };
        let tipo_clave = comun(&claves, clave_esperada);
        let tipo_valor = comun(&valores, valor_esperado);
        validar_clave(&tipo_clave, pares[0].0.posicion())?;
        let mut revisados = Vec::new();
        for ((clave, valor), (clave_ast, valor_ast)) in claves.into_iter().zip(valores).zip(pares) {
            let mismo = |valor: ir::Expresion, tipo: &Tipo, ast: &ast::Expresion, que: &str| {
                convertir(valor, tipo).map_err(|valor| {
                    Error::nuevo(
                        format!(
                            "todas las {que} de un diccionario deben ser del mismo tipo: se esperaba {} y esta es {}",
                            tipo.nombre(),
                            valor.tipo.nombre()
                        ),
                        ast.posicion(),
                    )
                })
            };
            revisados.push((
                mismo(clave, &tipo_clave, clave_ast, "claves")?,
                mismo(valor, &tipo_valor, valor_ast, "valores")?,
            ));
        }
        Ok(ir::Expresion {
            tipo: Tipo::Diccionario(Box::new(tipo_clave), Box::new(tipo_valor)),
            forma: FormaExpresion::Diccionario(revisados),
        })
    }

    fn valor(&mut self, expresion: &ast::Expresion) -> Result<ir::Expresion, Error> {
        self.valor_con(expresion, None)
    }

    /// Una expresión que tiene que producir un valor: no puede ser una llamada a una
    /// función que no regresa nada. `esperado` es el tipo que pide el lugar donde se usa,
    /// cuando se sabe; con él una lista vacía `[]` sabe de qué tipo es.
    fn valor_con(
        &mut self,
        expresion: &ast::Expresion,
        esperado: Option<&Tipo>,
    ) -> Result<ir::Expresion, Error> {
        let resultado = self.expresion_con(expresion, esperado)?;
        if resultado.tipo == Tipo::Nada {
            let mensaje = match expresion {
                ast::Expresion::Llamada { nombre, .. } => {
                    format!("la función '{nombre}' no regresa ningún valor")
                }
                ast::Expresion::Metodo { nombre, .. } => {
                    format!("el método '{nombre}' no regresa ningún valor")
                }
                _ => "esta expresión no tiene valor".to_string(),
            };
            return Err(Error::nuevo(mensaje, expresion.posicion()));
        }
        Ok(resultado)
    }

    fn expresion(&mut self, expresion: &ast::Expresion) -> Result<ir::Expresion, Error> {
        self.expresion_con(expresion, None)
    }

    fn expresion_con(
        &mut self,
        expresion: &ast::Expresion,
        esperado: Option<&Tipo>,
    ) -> Result<ir::Expresion, Error> {
        let (tipo, forma) = match expresion {
            ast::Expresion::Entero { valor, .. } => (Tipo::Entero, FormaExpresion::Entero(*valor)),
            ast::Expresion::Decimal { valor, .. } => {
                (Tipo::Decimal, FormaExpresion::Decimal(*valor))
            }
            ast::Expresion::Booleano { valor, .. } => {
                (Tipo::Booleano, FormaExpresion::Booleano(*valor))
            }
            ast::Expresion::Texto { partes, .. } => {
                let partes = partes
                    .iter()
                    .map(|parte| match parte {
                        ast::ParteTexto::Literal(texto) => Ok(Parte::Literal(texto.clone())),
                        ast::ParteTexto::Expresion(dentro) => {
                            let valor = self.valor(dentro)?;
                            mostrable(&valor, dentro.posicion())?;
                            Ok(Parte::Expresion(valor))
                        }
                        ast::ParteTexto::Formateada(dentro, formato, lugar) => {
                            let valor = self.valor(dentro)?;
                            validar_formato(formato, &valor.tipo).map_err(|(mensaje, ayuda)| {
                                Error::nuevo(mensaje, *lugar).con_ayuda(ayuda)
                            })?;
                            let formato = ir::Expresion {
                                tipo: Tipo::Texto,
                                forma: FormaExpresion::Texto(vec![Parte::Literal(formato.clone())]),
                            };
                            Ok(Parte::Expresion(ir::Expresion {
                                tipo: Tipo::Texto,
                                forma: FormaExpresion::Biblioteca {
                                    funcion: "formatear".to_string(),
                                    argumentos: vec![valor, formato],
                                },
                            }))
                        }
                    })
                    .collect::<Result<_, Error>>()?;
                (Tipo::Texto, FormaExpresion::Texto(partes))
            }
            ast::Expresion::Variable { nombre, posicion } => match self.buscar(nombre) {
                Some(tipo) => return self.leer_variable(nombre, tipo, *posicion),
                None => match self.constantes.get(nombre) {
                    Some((valor, _)) => return Ok(valor.clone()),
                    None => match self.firmas.get(nombre) {
                        Some(firma) if !nombre.contains(ast::SEPARADOR_DE_METODO) => {
                            if nombre.starts_with('_')
                                && firma.posicion.linea / LINEAS_POR_ARCHIVO
                                    != posicion.linea / LINEAS_POR_ARCHIVO
                            {
                                return Err(Error::nuevo(
                                    format!("'{nombre}' es privada de su módulo"),
                                    *posicion,
                                ));
                            }
                            let tipo = Tipo::Funcion(
                                firma.parametros.iter().map(|(_, t)| t.clone()).collect(),
                                Box::new(firma.retorno.clone()),
                            );
                            (
                                tipo,
                                FormaExpresion::FuncionNombrada {
                                    nombre: nombre.clone(),
                                    referencias: vec![false; firma.parametros.len()],
                                },
                            )
                        }
                        _ => return Err(self.variable_desconocida(nombre, *posicion)),
                    },
                },
            },
            ast::Expresion::Llamada {
                nombre,
                argumentos,
                posicion,
            } => {
                return self.llamada(nombre, argumentos, *posicion, esperado);
            }
            ast::Expresion::Metodo {
                objeto,
                nombre,
                argumentos,
                posicion,
            } => {
                return self.metodo(objeto, nombre, argumentos, *posicion);
            }
            ast::Expresion::Campo {
                objeto,
                nombre,
                posicion,
            } => {
                if let Some(enumeracion) = self.enumeracion_nombrada(objeto) {
                    return self.variante(&enumeracion, nombre, None, *posicion);
                }
                if let ast::Expresion::Variable { nombre: modulo, .. } = &**objeto
                    && let Some(indice) = self.modulos_importados.get(modulo)
                    && self.buscar(modulo).is_none()
                    && let Some((valor, definida)) = self.constantes.get(nombre)
                {
                    if definida.linea / LINEAS_POR_ARCHIVO != *indice {
                        return Err(Error::nuevo(
                            format!("el módulo {modulo} no tiene '{nombre}'"),
                            *posicion,
                        ));
                    }
                    return Ok(valor.clone());
                }
                if let ast::Expresion::Variable { nombre: modulo, .. } = &**objeto
                    && modulo == "mate"
                    && self.modulos.contains("mate")
                    && self.buscar(modulo).is_none()
                    && matches!(nombre.as_str(), "PI" | "E")
                {
                    return Ok(ir::Expresion {
                        tipo: Tipo::Decimal,
                        forma: FormaExpresion::Biblioteca {
                            funcion: format!("mate_{}", nombre.to_lowercase()),
                            argumentos: Vec::new(),
                        },
                    });
                }
                let objeto = self.valor(objeto)?;
                let tipo = self.tipo_de_campo(&objeto.tipo, nombre, *posicion)?;
                (
                    tipo,
                    FormaExpresion::Campo {
                        objeto: Box::new(objeto),
                        campo: nombre.clone(),
                    },
                )
            }
            ast::Expresion::Indice { objeto, indice, .. } => {
                let objeto_ir = self.valor(objeto)?;
                if let Tipo::Tupla(elementos) = &objeto_ir.tipo {
                    let escrito = match &**indice {
                        ast::Expresion::Entero { valor, .. } => Some(*valor),
                        ast::Expresion::Unaria {
                            operador: ast::OperadorUnario::Negativo,
                            operando,
                            ..
                        } => match &**operando {
                            ast::Expresion::Entero { valor, .. } => Some(-*valor),
                            _ => None,
                        },
                        _ => None,
                    };
                    let Some(escrito) = escrito else {
                        return Err(Error::nuevo(
                            "el índice de una tupla tiene que ser un número escrito, como t[0]",
                            indice.posicion(),
                        )
                        .con_ayuda("cada elemento de una tupla puede tener otro tipo, así que Culebra necesita saber cuál lees; para recorrer valores usa una Lista"));
                    };
                    let largo = elementos.len() as i64;
                    let real = if escrito < 0 {
                        escrito + largo
                    } else {
                        escrito
                    };
                    if !(0..largo).contains(&real) {
                        return Err(Error::nuevo(
                            format!(
                                "la tupla tiene {largo} elemento{} y el índice {escrito} queda fuera",
                                if largo == 1 { "" } else { "s" }
                            ),
                            indice.posicion(),
                        ));
                    }
                    let real = real as usize;
                    return Ok(ir::Expresion {
                        tipo: elementos[real].clone(),
                        forma: FormaExpresion::ElementoTupla {
                            tupla: Box::new(objeto_ir),
                            indice: real,
                        },
                    });
                }
                let (tipo, indice) = match &objeto_ir.tipo {
                    Tipo::Lista(elemento) => ((**elemento).clone(), self.indice(indice)?),
                    Tipo::Texto => (Tipo::Texto, self.indice(indice)?),
                    Tipo::Diccionario(clave, valor) => {
                        ((**valor).clone(), self.clave(indice, clave)?)
                    }
                    otro => {
                        return Err(Error::nuevo(
                            format!("un {} no tiene elementos para leer con [ ]", otro.nombre()),
                            objeto.posicion(),
                        ));
                    }
                };
                (
                    tipo,
                    FormaExpresion::Indice {
                        objeto: Box::new(objeto_ir),
                        indice: Box::new(indice),
                    },
                )
            }
            ast::Expresion::Tupla { elementos, .. } => {
                let esperados = match esperado {
                    Some(Tipo::Tupla(tipos)) if tipos.len() == elementos.len() => {
                        tipos.iter().map(Some).collect()
                    }
                    _ => vec![None; elementos.len()],
                };
                let mut valores = Vec::new();
                for (elemento, esperado) in elementos.iter().zip(esperados) {
                    let valor = self.valor_con(elemento, esperado)?;
                    let valor = match esperado {
                        Some(tipo) => convertir(valor, tipo).unwrap_or_else(|valor| valor),
                        None => valor,
                    };
                    valores.push(valor);
                }
                (
                    Tipo::Tupla(valores.iter().map(|v| v.tipo.clone()).collect()),
                    FormaExpresion::Tupla(valores),
                )
            }
            ast::Expresion::Lista {
                elementos,
                posicion,
            } => return self.lista(elementos, *posicion, esperado),
            ast::Expresion::Diccionario { pares, posicion } => {
                return self.diccionario(pares, *posicion, esperado);
            }
            ast::Expresion::Comprension {
                elemento,
                variables,
                coleccion,
                condicion,
                ..
            } => {
                return self.comprension(elemento, variables, coleccion, condicion.as_deref());
            }
            ast::Expresion::Funcion {
                parametros,
                cuerpo,
                posicion,
            } => return self.anonima(parametros, cuerpo, esperado, *posicion),
            ast::Expresion::Nada { posicion } => match esperado {
                Some(tipo @ Tipo::Opcion(_)) => (tipo.clone(), FormaExpresion::Nada),
                _ => {
                    return Err(Error::nuevo("no sé de qué tipo es este nada", *posicion)
                        .con_ayuda(
                            "dale tipo a la variable, por ejemplo: x: Opción[Entero] = nada",
                        ));
                }
            },
            ast::Expresion::Probar { valor, posicion } => {
                if self.anonima.is_some() {
                    return Err(Error::nuevo(
                        "? no se puede usar dentro de una función anónima",
                        *posicion,
                    )
                    .con_ayuda(
                        "? regresa de la función que lo contiene; usa coincidir o valor_o",
                    ));
                }
                let valor = self.valor(valor)?;
                let tipo = match (&valor.tipo, &self.retorno) {
                    (Tipo::Resultado(dato, error), Tipo::Resultado(_, error_funcion))
                        if error == error_funcion =>
                    {
                        (**dato).clone()
                    }
                    (Tipo::Resultado(_, error), Tipo::Resultado(_, error_funcion)) => {
                        return Err(Error::nuevo(
                            format!(
                                "el error de este Resultado es {} y la función regresa errores {}",
                                error.nombre(),
                                error_funcion.nombre()
                            ),
                            *posicion,
                        ));
                    }
                    (Tipo::Opcion(dato), Tipo::Opcion(_)) => (**dato).clone(),
                    (Tipo::Resultado(..), _) => {
                        return Err(Error::nuevo(
                            "? solo se usa dentro de una función que regresa un Resultado",
                            *posicion,
                        )
                        .con_ayuda("revisa el valor con coincidir, o cambia el tipo de regreso de la función"));
                    }
                    (Tipo::Opcion(_), _) => {
                        return Err(Error::nuevo(
                            "? con una Opción solo se usa dentro de una función que regresa una Opción",
                            *posicion,
                        )
                        .con_ayuda("revisa el valor con coincidir, o usa valor_o(...)"));
                    }
                    (otro, _) => {
                        return Err(Error::nuevo(
                            format!(
                                "? se usa con un Resultado o una Opción, y esto es {}",
                                otro.nombre()
                            ),
                            *posicion,
                        ));
                    }
                };
                self.usa_probar = true;
                (tipo, FormaExpresion::Probar(Box::new(valor)))
            }
            ast::Expresion::Construir {
                tipo,
                argumentos,
                posicion,
            } => {
                let tipo = tipo_escrito(tipo, self.definiciones)?;
                if !argumentos.is_empty() {
                    return Err(Error::nuevo(
                        format!("{}() se crea vacía, sin argumentos", tipo.nombre()),
                        *posicion,
                    )
                    .con_ayuda("para crearla con elementos escribe una lista: [1, 2, 3]"));
                }
                let forma = match tipo {
                    Tipo::Diccionario(..) => FormaExpresion::Diccionario(Vec::new()),
                    Tipo::Lista(_) => FormaExpresion::Lista(Vec::new()),
                    ref otro => {
                        return Err(Error::nuevo(
                            format!("{}() no se puede crear así", otro.nombre()),
                            *posicion,
                        ));
                    }
                };
                (tipo, forma)
            }
            ast::Expresion::Unaria {
                operador,
                operando,
                posicion,
            } => {
                let operando = self.valor(operando)?;
                let tipo = match (operador, &operando.tipo) {
                    (OperadorUnario::Negativo, tipo) if tipo.es_numero() => tipo.clone(),
                    (OperadorUnario::No, Tipo::Booleano) => Tipo::Booleano,
                    (OperadorUnario::Negativo, tipo) => {
                        return Err(Error::nuevo(
                            format!("no puedo cambiar el signo de un {}", tipo.nombre()),
                            *posicion,
                        ));
                    }
                    (OperadorUnario::No, tipo) => {
                        return Err(Error::nuevo(
                            format!("no solo se usa con Booleanos y esto es {}", tipo.nombre()),
                            *posicion,
                        ));
                    }
                };
                (
                    tipo,
                    FormaExpresion::Unaria {
                        operador: *operador,
                        operando: Box::new(operando),
                    },
                )
            }
            ast::Expresion::Binaria {
                operador,
                izquierda,
                derecha,
                posicion,
            } => {
                let izquierda = self.valor(izquierda)?;
                let derecha = self.valor(derecha)?;
                return binaria(*operador, izquierda, derecha, *posicion);
            }
        };
        Ok(ir::Expresion { tipo, forma })
    }

    fn lista(
        &mut self,
        elementos: &[ast::Expresion],
        posicion: Posicion,
        esperado: Option<&Tipo>,
    ) -> Result<ir::Expresion, Error> {
        let esperado_elemento = match esperado {
            Some(Tipo::Lista(elemento)) => Some((**elemento).clone()),
            _ => None,
        };
        if elementos.is_empty() {
            let Some(elemento) = esperado_elemento else {
                return Err(
                    Error::nuevo("no sé de qué tipo es esta lista vacía", posicion)
                        .con_ayuda("créala con su tipo, por ejemplo: numeros = Lista[Entero]()"),
                );
            };
            return Ok(ir::Expresion {
                tipo: Tipo::Lista(Box::new(elemento)),
                forma: FormaExpresion::Lista(Vec::new()),
            });
        }
        let mut valores = Vec::new();
        for elemento in elementos {
            valores.push(self.valor_con(elemento, esperado_elemento.as_ref())?);
        }
        let tipo = match esperado_elemento {
            Some(tipo) => tipo,
            None if valores.iter().all(|v| v.tipo.es_numero())
                && valores.iter().any(|v| v.tipo == Tipo::Decimal) =>
            {
                Tipo::Decimal
            }
            None => valores[0].tipo.clone(),
        };
        let mut convertidos = Vec::new();
        for (valor, elemento) in valores.into_iter().zip(elementos) {
            let valor = convertir(valor, &tipo).map_err(|valor| {
                Error::nuevo(
                    format!(
                        "todos los elementos de una lista deben ser del mismo tipo: se esperaba {} y este es {}",
                        tipo.nombre(),
                        valor.tipo.nombre()
                    ),
                    elemento.posicion(),
                )
            })?;
            convertidos.push(valor);
        }
        Ok(ir::Expresion {
            tipo: Tipo::Lista(Box::new(tipo)),
            forma: FormaExpresion::Lista(convertidos),
        })
    }

    fn tipo_de_campo(&self, tipo: &Tipo, campo: &str, posicion: Posicion) -> Result<Tipo, Error> {
        let Tipo::Estructura(nombre) = tipo else {
            return Err(Error::nuevo(
                format!("un {} no tiene campos", tipo.nombre()),
                posicion,
            ));
        };
        let campos = &self.definiciones.estructuras[nombre];
        match campos.iter().find(|(c, _)| c == campo) {
            Some((_, tipo)) => Ok(tipo.clone()),
            None => {
                let nombres: Vec<&str> = campos.iter().map(|(c, _)| c.as_str()).collect();
                let ayuda = match sugerencias::parecido(campo, nombres.iter().copied()) {
                    Some(parecido) => format!("¿quisiste decir '{parecido}'?"),
                    None => format!("sus campos son: {}", nombres.join(", ")),
                };
                Err(
                    Error::nuevo(format!("{nombre} no tiene el campo '{campo}'"), posicion)
                        .con_ayuda(ayuda),
                )
            }
        }
    }

    /// La lectura de una variable. Dentro de una función anónima, una variable de afuera se
    /// captura: se copia al crear la función, así que solo vale si nunca cambia.
    fn leer_variable(
        &mut self,
        nombre: &str,
        tipo: Tipo,
        posicion: Posicion,
    ) -> Result<ir::Expresion, Error> {
        let variable = |nombre: String| ir::Expresion {
            tipo: tipo.clone(),
            forma: FormaExpresion::Variable(nombre),
        };
        let Some(anonima) = &self.anonima else {
            return Ok(variable(nombre.to_string()));
        };
        let nivel = self
            .ambitos
            .iter()
            .rposition(|ambito| ambito.contains_key(nombre))
            .unwrap_or(0);
        if nivel > anonima.ambito {
            return Ok(variable(nombre.to_string()));
        }
        let interno = nombre_en_anonima(nombre);
        if nivel == anonima.ambito {
            return Ok(variable(interno));
        }
        if !self.capturables.contains(nombre) {
            return Err(Error::nuevo(
                format!("la función anónima no puede usar '{nombre}' porque esa variable cambia"),
                posicion,
            )
            .con_ayuda(
                "una función anónima copia las variables que usa al crearse; usa solo variables que se asignan una vez, fuera de ciclos y condiciones, o parámetros que no se reasignan",
            ));
        }
        let anonima = self.anonima.as_mut().expect("hay una función anónima");
        if !anonima.capturas.iter().any(|(n, _)| *n == interno) {
            anonima
                .capturas
                .push((interno.clone(), variable(nombre.to_string())));
        }
        Ok(variable(interno))
    }

    /// `(a, b) => a + b`. Los tipos de los parámetros salen del lugar donde se usa.
    fn anonima(
        &mut self,
        parametros: &[String],
        cuerpo: &ast::Expresion,
        esperado: Option<&Tipo>,
        posicion: Posicion,
    ) -> Result<ir::Expresion, Error> {
        if self.anonima.is_some() {
            return Err(
                Error::nuevo("una función anónima no puede tener otra adentro", posicion)
                    .con_ayuda("define la de adentro como una función con nombre"),
            );
        }
        let Some(Tipo::Funcion(tipos, retorno)) = esperado else {
            return Err(Error::nuevo(
                "no sé de qué tipo son los parámetros de esta función anónima",
                posicion,
            )
            .con_ayuda("úsala donde se espera una Función, como un argumento, o escribe el tipo: f: Función[Entero, Entero] = x => x * 2"));
        };
        if tipos.len() != parametros.len() {
            return Err(Error::nuevo(
                format!(
                    "aquí se espera una {} y la función anónima recibe {} parámetro{}",
                    esperado.map(Tipo::nombre).unwrap_or_default(),
                    parametros.len(),
                    if parametros.len() == 1 { "" } else { "s" }
                ),
                posicion,
            ));
        }
        for (i, parametro) in parametros.iter().enumerate() {
            if parametros[..i].contains(parametro) {
                return Err(Error::nuevo(
                    format!("el parámetro '{parametro}' está repetido"),
                    posicion,
                ));
            }
        }
        let ambito = self.ambitos.len();
        self.ambitos.push(
            parametros
                .iter()
                .cloned()
                .zip(tipos.iter().cloned())
                .collect(),
        );
        self.anonima = Some(EnAnonima {
            ambito,
            capturas: Vec::new(),
        });
        let resultado = if **retorno == Tipo::Nada {
            self.expresion(cuerpo)
        } else {
            self.valor_con(cuerpo, Some(retorno))
        };
        self.ambitos.pop();
        let capturas = self.anonima.take().map(|a| a.capturas).unwrap_or_default();
        let cuerpo_ir = resultado?;
        let cuerpo_ir = convertir(cuerpo_ir, retorno).map_err(|valor| {
            Error::nuevo(
                format!(
                    "la función anónima debe regresar un {} y regresa un {}",
                    retorno.nombre(),
                    valor.tipo.nombre()
                ),
                cuerpo.posicion(),
            )
        })?;
        Ok(ir::Expresion {
            tipo: Tipo::Funcion(tipos.clone(), retorno.clone()),
            forma: FormaExpresion::Anonima {
                parametros: parametros
                    .iter()
                    .map(|p| nombre_en_anonima(p))
                    .zip(tipos.iter().cloned())
                    .collect(),
                capturas,
                cuerpo: Box::new(cuerpo_ir),
            },
        })
    }

    /// `f(3)` cuando `f` es una variable que guarda una función.
    fn llamar_valor(
        &mut self,
        nombre: &str,
        tipo: Tipo,
        argumentos: &[ast::Argumento],
        posicion: Posicion,
    ) -> Result<ir::Expresion, Error> {
        let Tipo::Funcion(parametros, retorno) = &tipo else {
            return Err(Error::nuevo(
                format!("'{nombre}' es una variable, no una función"),
                posicion,
            )
            .con_ayuda(format!(
                "para usar su valor escribe {nombre}, sin paréntesis"
            )));
        };
        if let Some(argumento) = argumentos.iter().find(|a| a.nombre.is_some()) {
            return Err(Error::nuevo(
                "una función guardada en una variable no recibe argumentos con nombre",
                argumento.posicion,
            ));
        }
        if parametros.len() != argumentos.len() {
            return Err(Error::nuevo(
                format!(
                    "'{nombre}' recibe {} argumento{} y le diste {}",
                    parametros.len(),
                    if parametros.len() == 1 { "" } else { "s" },
                    argumentos.len()
                ),
                posicion,
            ));
        }
        let funcion = self.leer_variable(nombre, tipo.clone(), posicion)?;
        let mut valores = Vec::new();
        for (argumento, esperado) in argumentos.iter().zip(parametros) {
            let valor = self.valor_con(&argumento.valor, Some(esperado))?;
            let valor = convertir(valor, esperado).map_err(|valor| {
                Error::nuevo(
                    format!(
                        "'{nombre}' espera un {} y le diste un {}",
                        esperado.nombre(),
                        valor.tipo.nombre()
                    ),
                    argumento.valor.posicion(),
                )
            })?;
            valores.push(valor);
        }
        Ok(ir::Expresion {
            tipo: (**retorno).clone(),
            forma: FormaExpresion::LlamarValor {
                funcion: Box::new(funcion),
                argumentos: valores,
            },
        })
    }

    /// `p.distancia(q)` llama a `Punto·distancia(p, q)`. El objeto se evalúa primero, como
    /// en Python.
    fn llamar_metodo(
        &mut self,
        funcion: &str,
        objeto: ir::Expresion,
        argumentos: &[ast::Argumento],
        posicion: Posicion,
    ) -> Result<ir::Expresion, Error> {
        let firma = &self.firmas[funcion];
        let retorno = firma.retorno.clone();
        let parametros = firma.parametros[1..].to_vec();
        let valores = self.ordenar_argumentos(
            &format!("'{}'", ast::nombre_visible(funcion)),
            "parámetro",
            argumentos,
            &parametros,
            posicion,
        )?;
        let orden: Vec<usize> = std::iter::once(0)
            .chain(valores.iter().map(|(orden, _)| orden + 1))
            .collect();
        let en_orden = orden.windows(2).all(|par| par[0] < par[1]);
        let mut escritos_en = vec![0; orden.len()];
        for (parametro, escrito) in orden.iter().enumerate() {
            escritos_en[*escrito] = parametro;
        }
        let argumentos: Vec<ir::Expresion> = std::iter::once(objeto)
            .chain(valores.into_iter().map(|(_, valor)| valor))
            .collect();
        Ok(ir::Expresion {
            tipo: retorno,
            forma: FormaExpresion::Llamada {
                nombre: funcion.to_string(),
                referencias: vec![false; argumentos.len()],
                argumentos,
                orden: (!en_orden).then_some(escritos_en),
            },
        })
    }

    fn llamada(
        &mut self,
        nombre: &str,
        argumentos: &[ast::Argumento],
        posicion: Posicion,
        esperado: Option<&Tipo>,
    ) -> Result<ir::Expresion, Error> {
        if let Some(tipo) = self.buscar(nombre) {
            return self.llamar_valor(nombre, tipo, argumentos, posicion);
        }
        if matches!(nombre, "algo" | "ok" | "error") {
            return self.envolver(nombre, argumentos, posicion, esperado);
        }
        if matches!(nombre, "leer_línea" | "leer_linea") {
            return self.biblioteca(
                "leer_linea",
                "leer_línea",
                argumentos,
                &[],
                Tipo::Opcion(Box::new(Tipo::Texto)),
                posicion,
            );
        }
        if !INTEGRADAS.contains(&nombre) {
            if let Some(campos) = self.definiciones.estructuras.get(nombre) {
                let valores = self.ordenar_argumentos(
                    &format!("'{nombre}'"),
                    "campo",
                    argumentos,
                    campos,
                    posicion,
                )?;
                // Los campos se guardan en el orden escrito: Rust evalúa así una estructura
                // literal, igual que Python evalúa los argumentos.
                let mut escritos: Vec<(usize, (String, ir::Expresion))> = valores
                    .into_iter()
                    .zip(campos)
                    .map(|((orden, valor), (campo, _))| (orden, (campo.clone(), valor)))
                    .collect();
                escritos.sort_by_key(|(orden, _)| *orden);
                return Ok(ir::Expresion {
                    tipo: Tipo::Estructura(nombre.to_string()),
                    forma: FormaExpresion::Construir {
                        estructura: nombre.to_string(),
                        campos: escritos.into_iter().map(|(_, campo)| campo).collect(),
                    },
                });
            }
            if let Some(firma) = self.firmas.get(nombre)
                && nombre.starts_with('_')
                && firma.posicion.linea / LINEAS_POR_ARCHIVO != posicion.linea / LINEAS_POR_ARCHIVO
            {
                return Err(
                    Error::nuevo(format!("'{nombre}' es privada de su módulo"), posicion)
                        .con_ayuda(
                            "un nombre que empieza con _ solo se usa en el archivo que lo define",
                        ),
                );
            }
            let Some(firma) = self.firmas.get(nombre) else {
                // Una función del programa con el mismo nombre gana, como en Python.
                if let Some(integrada) = self.integrada(nombre, argumentos, posicion)? {
                    return Ok(integrada);
                }
                return Err(self.funcion_desconocida(nombre, posicion));
            };
            let valores = self.ordenar_argumentos(
                &format!("'{nombre}'"),
                "parámetro",
                argumentos,
                &firma.parametros,
                posicion,
            )?;
            let orden: Vec<usize> = valores.iter().map(|(orden, _)| *orden).collect();
            let en_orden = orden.windows(2).all(|par| par[0] < par[1]);
            let mut escritos_en = vec![0; orden.len()];
            for (parametro, escrito) in orden.iter().enumerate() {
                escritos_en[*escrito] = parametro;
            }
            return Ok(ir::Expresion {
                tipo: firma.retorno.clone(),
                forma: FormaExpresion::Llamada {
                    nombre: nombre.to_string(),
                    referencias: vec![false; valores.len()],
                    argumentos: valores.into_iter().map(|(_, valor)| valor).collect(),
                    orden: (!en_orden).then_some(escritos_en),
                },
            });
        }

        let argumentos = sin_nombres(nombre, argumentos)?;
        let mut valores = Vec::new();
        for argumento in &argumentos {
            valores.push(self.valor(argumento)?);
        }
        let un_argumento = |valores: Vec<ir::Expresion>| -> Result<ir::Expresion, Error> {
            let cantidad = valores.len();
            valores
                .into_iter()
                .next()
                .filter(|_| cantidad == 1)
                .ok_or_else(|| {
                    Error::nuevo(
                        format!("{nombre} recibe 1 argumento y le diste {cantidad}"),
                        posicion,
                    )
                })
        };

        let (tipo, forma) = match nombre {
            "imprimir" => {
                for valor in &valores {
                    mostrable(valor, posicion)?;
                }
                (Tipo::Nada, FormaExpresion::Imprimir(valores))
            }
            "texto" => {
                let valor = un_argumento(valores)?;
                mostrable(&valor, posicion)?;
                (Tipo::Texto, FormaExpresion::ATexto(Box::new(valor)))
            }
            "entero" => {
                let valor = un_argumento(valores)?;
                match valor.tipo {
                    Tipo::Entero => return Ok(valor),
                    Tipo::Decimal => (Tipo::Entero, FormaExpresion::AEntero(Box::new(valor))),
                    otro => {
                        return Err(Error::nuevo(
                            format!(
                                "todavía no se puede convertir un {} a Entero",
                                otro.nombre()
                            ),
                            posicion,
                        ));
                    }
                }
            }
            "decimal" => {
                let valor = un_argumento(valores)?;
                if !valor.tipo.es_numero() {
                    return Err(Error::nuevo(
                        format!("no puedo convertir un {} a Decimal", valor.tipo.nombre()),
                        posicion,
                    ));
                }
                return Ok(a_decimal(valor));
            }
            "longitud" => {
                let valor = un_argumento(valores)?;
                if !matches!(
                    valor.tipo,
                    Tipo::Texto | Tipo::Lista(_) | Tipo::Diccionario(..)
                ) {
                    return Err(Error::nuevo(
                        format!(
                            "longitud recibe un Texto, una Lista o un Diccionario y le diste un {}",
                            valor.tipo.nombre()
                        ),
                        posicion,
                    ));
                }
                (Tipo::Entero, FormaExpresion::Longitud(Box::new(valor)))
            }
            _ => {
                return Err(
                    Error::nuevo("rango solo se puede usar en un para", posicion)
                        .con_ayuda("por ejemplo: para i en rango(10):"),
                );
            }
        };
        Ok(ir::Expresion { tipo, forma })
    }

    /// `algo(x)`, `ok(x)` y `error(x)`. El tipo que no se ve en el argumento (el error de
    /// un `ok`, el valor de un `error`) sale del lugar donde se usa.
    fn envolver(
        &mut self,
        nombre: &str,
        argumentos: &[ast::Argumento],
        posicion: Posicion,
        esperado: Option<&Tipo>,
    ) -> Result<ir::Expresion, Error> {
        let argumentos = sin_nombres(nombre, argumentos)?;
        let [argumento] = argumentos.as_slice() else {
            return Err(Error::nuevo(
                format!(
                    "{nombre} recibe 1 argumento y le diste {}",
                    argumentos.len()
                ),
                posicion,
            ));
        };
        let interno = match (nombre, esperado) {
            ("algo", Some(Tipo::Opcion(valor))) => Some((**valor).clone()),
            ("ok", Some(Tipo::Resultado(valor, _))) => Some((**valor).clone()),
            ("error", Some(Tipo::Resultado(_, error))) => Some((**error).clone()),
            _ => None,
        };
        let valor = self.valor_con(argumento, interno.as_ref())?;
        let valor = match &interno {
            Some(tipo) => convertir(valor, tipo).map_err(|valor| {
                Error::nuevo(
                    format!(
                        "aquí se espera {nombre}({}) y le diste un {}",
                        tipo.nombre(),
                        valor.tipo.nombre()
                    ),
                    argumento.posicion(),
                )
            })?,
            None => valor,
        };
        let (tipo, forma) = match (nombre, esperado) {
            ("algo", _) => (
                Tipo::Opcion(Box::new(valor.tipo.clone())),
                FormaExpresion::Algo(Box::new(valor)),
            ),
            ("ok", Some(tipo @ Tipo::Resultado(..))) => {
                (tipo.clone(), FormaExpresion::Ok(Box::new(valor)))
            }
            ("error", Some(tipo @ Tipo::Resultado(..))) => {
                (tipo.clone(), FormaExpresion::Error(Box::new(valor)))
            }
            _ => {
                return Err(Error::nuevo(
                    format!("no sé de qué tipo es el Resultado de este {nombre}(...)"),
                    posicion,
                )
                .con_ayuda("úsalo donde se sepa el tipo, como en regresa, o dale tipo a la variable: r: Resultado[Entero, Texto] = ..."));
            }
        };
        Ok(ir::Expresion { tipo, forma })
    }

    /// Si la expresión es el nombre de una enumeración (y no una variable), su nombre.
    fn enumeracion_nombrada(&self, expresion: &ast::Expresion) -> Option<String> {
        match expresion {
            ast::Expresion::Variable { nombre, .. }
                if self.buscar(nombre).is_none()
                    && self.definiciones.enumeraciones.contains_key(nombre) =>
            {
                Some(nombre.clone())
            }
            _ => None,
        }
    }

    /// `Forma.Circulo(2.0)` o `Forma.Vacio`. `argumentos` es `None` cuando no hay paréntesis.
    fn variante(
        &mut self,
        enumeracion: &str,
        variante: &str,
        argumentos: Option<&[ast::Argumento]>,
        posicion: Posicion,
    ) -> Result<ir::Expresion, Error> {
        let variantes = &self.definiciones.enumeraciones[enumeracion];
        let Some((_, campos)) = variantes.iter().find(|(v, _)| v == variante) else {
            let nombres: Vec<&str> = variantes.iter().map(|(v, _)| v.as_str()).collect();
            return Err(Error::nuevo(
                format!("{enumeracion} no tiene la variante '{variante}'"),
                posicion,
            )
            .con_ayuda(format!("sus variantes son: {}", nombres.join(", "))));
        };
        let campos = campos.clone();
        let argumentos = match argumentos {
            None if campos.is_empty() => &[][..],
            None => {
                return Err(Error::nuevo(
                    format!("{enumeracion}.{variante} lleva datos"),
                    posicion,
                )
                .con_ayuda(format!(
                    "escríbelos entre paréntesis: {enumeracion}.{variante}(...)"
                )));
            }
            Some(_) if campos.is_empty() => {
                return Err(Error::nuevo(
                    format!("{enumeracion}.{variante} no lleva datos"),
                    posicion,
                )
                .con_ayuda(format!(
                    "escríbela sin paréntesis: {enumeracion}.{variante}"
                )));
            }
            Some(argumentos) => argumentos,
        };
        let valores = self.ordenar_argumentos(
            &format!("'{enumeracion}.{variante}'"),
            "campo",
            argumentos,
            &campos,
            posicion,
        )?;
        let mut escritos: Vec<(usize, (String, ir::Expresion))> = valores
            .into_iter()
            .zip(&campos)
            .map(|((orden, valor), (campo, _))| (orden, (campo.clone(), valor)))
            .collect();
        escritos.sort_by_key(|(orden, _)| *orden);
        Ok(ir::Expresion {
            tipo: Tipo::Enumeracion(enumeracion.to_string()),
            forma: FormaExpresion::Variante {
                enumeracion: enumeracion.to_string(),
                variante: variante.to_string(),
                campos: escritos.into_iter().map(|(_, campo)| campo).collect(),
            },
        })
    }

    /// Acomoda los argumentos de una llamada en el orden de los parámetros (o campos).
    /// Devuelve, para cada parámetro, la posición en que se escribió su argumento y su valor
    /// ya convertido al tipo del parámetro.
    fn ordenar_argumentos(
        &mut self,
        quien: &str,
        que: &str,
        argumentos: &[ast::Argumento],
        parametros: &[(String, Tipo)],
        posicion: Posicion,
    ) -> Result<Vec<(usize, ir::Expresion)>, Error> {
        let firma: Vec<String> = parametros
            .iter()
            .map(|(nombre, tipo)| format!("{nombre}: {}", tipo.nombre()))
            .collect();
        let firma = format!("{quien} recibe: {}", firma.join(", "));
        let mut asignados: Vec<Option<(usize, &ast::Argumento)>> = vec![None; parametros.len()];
        let mut hubo_nombre = false;
        for (escrito, argumento) in argumentos.iter().enumerate() {
            let indice = match &argumento.nombre {
                None => {
                    if hubo_nombre {
                        return Err(Error::nuevo(
                            "un argumento sin nombre no puede ir después de uno con nombre",
                            argumento.posicion,
                        ));
                    }
                    if escrito >= parametros.len() {
                        return Err(Error::nuevo(
                            format!(
                                "{quien} recibe {} argumento{} y le diste {}",
                                parametros.len(),
                                if parametros.len() == 1 { "" } else { "s" },
                                argumentos.len()
                            ),
                            posicion,
                        )
                        .con_ayuda(firma));
                    }
                    escrito
                }
                Some(nombre) => {
                    hubo_nombre = true;
                    let Some(indice) = parametros.iter().position(|(p, _)| p == nombre) else {
                        let nombres: Vec<&str> =
                            parametros.iter().map(|(p, _)| p.as_str()).collect();
                        return Err(Error::nuevo(
                            format!("{quien} no tiene un {que} llamado '{nombre}'"),
                            argumento.posicion,
                        )
                        .con_ayuda(if nombres.is_empty() {
                            format!("{quien} no recibe argumentos")
                        } else {
                            format!("los que tiene son: {}", nombres.join(", "))
                        }));
                    };
                    indice
                }
            };
            if asignados[indice].is_some() {
                return Err(Error::nuevo(
                    format!("el {que} '{}' ya recibió un valor", parametros[indice].0),
                    argumento.posicion,
                ));
            }
            asignados[indice] = Some((escrito, argumento));
        }

        let mut evaluados: Vec<(usize, usize, &ast::Argumento)> = Vec::new();
        for (indice, asignado) in asignados.iter().enumerate() {
            match asignado {
                Some((escrito, argumento)) => evaluados.push((*escrito, indice, argumento)),
                None if argumentos.iter().all(|a| a.nombre.is_none()) => {
                    return Err(Error::nuevo(
                        format!(
                            "{quien} recibe {} argumento{} y le diste {}",
                            parametros.len(),
                            if parametros.len() == 1 { "" } else { "s" },
                            argumentos.len()
                        ),
                        posicion,
                    )
                    .con_ayuda(firma));
                }
                None => {
                    return Err(Error::nuevo(
                        format!("a {quien} le falta el {que} '{}'", parametros[indice].0),
                        posicion,
                    ));
                }
            }
        }
        // Se revisan en el orden escrito para que los errores salgan en ese orden.
        evaluados.sort_by_key(|(escrito, _, _)| *escrito);
        let mut valores: Vec<Option<(usize, ir::Expresion)>> = vec![None; parametros.len()];
        for (escrito, indice, argumento) in evaluados {
            let (parametro, tipo) = &parametros[indice];
            let valor = self.valor_con(&argumento.valor, Some(tipo))?;
            let valor = convertir(valor, tipo).map_err(|valor| {
                Error::nuevo(
                    format!(
                        "el {que} '{parametro}' de {quien} es {} y le diste un {}",
                        tipo.nombre(),
                        valor.tipo.nombre()
                    ),
                    argumento.valor.posicion(),
                )
            })?;
            valores[indice] = Some((escrito, valor));
        }
        Ok(valores.into_iter().flatten().collect())
    }

    fn metodo(
        &mut self,
        objeto: &ast::Expresion,
        nombre: &str,
        argumentos: &[ast::Argumento],
        posicion: Posicion,
    ) -> Result<ir::Expresion, Error> {
        if let Some(enumeracion) = self.enumeracion_nombrada(objeto) {
            return self.variante(&enumeracion, nombre, Some(argumentos), posicion);
        }
        if let ast::Expresion::Variable { nombre: modulo, .. } = objeto
            && let Some(indice) = self.modulos_importados.get(modulo).copied()
            && self.buscar(modulo).is_none()
        {
            let definida_ahi = |linea: usize| linea / LINEAS_POR_ARCHIVO == indice;
            let en_modulo = self
                .firmas
                .get(nombre)
                .is_some_and(|firma| definida_ahi(firma.posicion.linea))
                || self
                    .definiciones
                    .posiciones
                    .get(nombre)
                    .is_some_and(|p| definida_ahi(p.linea));
            if !en_modulo {
                return Err(Error::nuevo(
                    format!("el módulo {modulo} no tiene '{nombre}'"),
                    posicion,
                ));
            }
            return self.llamada(nombre, argumentos, posicion, None);
        }
        if let ast::Expresion::Variable { nombre: modulo, .. } = objeto
            && let Some(funciones) = self.externos.get(modulo)
            && self.buscar(modulo).is_none()
        {
            let Some(firma) = funciones.get(nombre) else {
                let mut nombres: Vec<&str> = funciones.keys().map(String::as_str).collect();
                nombres.sort();
                return Err(Error::nuevo(
                    format!("no declaraste la función '{nombre}' del crate {modulo}"),
                    posicion,
                )
                .con_ayuda(format!(
                    "escribe su firma debajo de usar rust::{modulo}; las declaradas son: {}",
                    if nombres.is_empty() {
                        "ninguna".to_string()
                    } else {
                        nombres.join(", ")
                    }
                )));
            };
            let valores = self.ordenar_argumentos(
                &format!("'{modulo}.{nombre}'"),
                "parámetro",
                argumentos,
                &firma.parametros,
                posicion,
            )?;
            if valores.windows(2).any(|par| par[0].0 > par[1].0) {
                return Err(Error::nuevo(
                    format!("los argumentos de '{modulo}.{nombre}' van en orden"),
                    posicion,
                )
                .con_ayuda(
                    "las funciones de un crate no reciben argumentos con nombre fuera de orden",
                ));
            }
            return Ok(ir::Expresion {
                tipo: firma.retorno.clone(),
                forma: FormaExpresion::Externa {
                    modulo: modulo.clone(),
                    funcion: nombre.to_string(),
                    argumentos: valores.into_iter().map(|(_, valor)| valor).collect(),
                },
            });
        }
        if let ast::Expresion::Variable { nombre: modulo, .. } = objeto
            && matches!(modulo.as_str(), "mate" | "tiempo" | "azar" | "json")
            && self.modulos.contains(modulo)
            && self.buscar(modulo).is_none()
        {
            return self.funcion_de_modulo(modulo, nombre, argumentos, posicion);
        }
        if let ast::Expresion::Variable { nombre: modulo, .. } = objeto
            && modulo == "sistema"
            && self.modulos.contains(modulo)
            && self.buscar(modulo).is_none()
        {
            match nombre {
                "salir" => {
                    return self.biblioteca(
                        "sistema_salir",
                        "sistema.salir",
                        argumentos,
                        &[Tipo::Entero],
                        Tipo::Nada,
                        posicion,
                    );
                }
                "variable" => {
                    return self.biblioteca(
                        "sistema_variable",
                        "sistema.variable",
                        argumentos,
                        &[Tipo::Texto],
                        Tipo::Opcion(Box::new(Tipo::Texto)),
                        posicion,
                    );
                }
                _ => {}
            }
            if nombre != "argumentos" || !argumentos.is_empty() {
                return Err(Error::nuevo(
                    format!("el módulo sistema no tiene la función '{nombre}' con esos argumentos"),
                    posicion,
                )
                .con_ayuda("sus funciones son: argumentos(), variable(nombre) y salir(código)"));
            }
            return Ok(ir::Expresion {
                tipo: Tipo::Lista(Box::new(Tipo::Texto)),
                forma: FormaExpresion::Argumentos,
            });
        }
        if let ast::Expresion::Variable {
            nombre: modulo,
            posicion: posicion_modulo,
        } = objeto
            && modulo == "archivo"
            && self.buscar(modulo).is_none()
        {
            if !self.modulos.contains(modulo) {
                return Err(
                    Error::nuevo("no existe la variable 'archivo'", *posicion_modulo).con_ayuda(
                        "para leer archivos escribe usar es::archivo al inicio del programa",
                    ),
                );
            }
            return self.funcion_de_archivo(nombre, argumentos, posicion);
        }
        let objeto = self.valor(objeto)?;
        if let Tipo::Estructura(estructura) = &objeto.tipo {
            let funcion = ast::nombre_de_metodo(estructura, nombre);
            if self.firmas.contains_key(&funcion) {
                return self.llamar_metodo(&funcion, objeto, argumentos, posicion);
            }
            let prefijo = ast::nombre_de_metodo(estructura, "");
            let mut metodos: Vec<&str> = self
                .firmas
                .keys()
                .filter_map(|f| f.strip_prefix(prefijo.as_str()))
                .collect();
            metodos.sort();
            let error = Error::nuevo(
                format!("un {estructura} no tiene el método '{nombre}'"),
                posicion,
            );
            return Err(if metodos.is_empty() {
                error.con_ayuda(format!(
                    "{estructura} no tiene métodos; se escriben dentro de la estructura: función {nombre}(yo):"
                ))
            } else {
                error.con_ayuda(format!("sus métodos son: {}", metodos.join(", ")))
            });
        }
        let canonico = sin_acentos(nombre);
        if canonico == "ordenar"
            && matches!(objeto.tipo, Tipo::Lista(_))
            && argumentos.iter().any(|a| a.nombre.is_some())
        {
            return self.ordenar_con(objeto, argumentos, posicion);
        }
        let argumentos = sin_nombres(nombre, argumentos)?;
        let entero = Tipo::Entero;
        let texto = Tipo::Texto;
        let lista_de_textos = Tipo::Lista(Box::new(Tipo::Texto));
        let (parametros, retorno): (Vec<&Tipo>, Tipo) = match (&objeto.tipo, canonico.as_str()) {
            (Tipo::Lista(elemento), metodo) => {
                let elemento = &**elemento;
                match (metodo, argumentos.len()) {
                    ("agregar", _) => (vec![elemento], Tipo::Nada),
                    ("sacar", 1) => (vec![&entero], elemento.clone()),
                    ("sacar", _) => (vec![], elemento.clone()),
                    ("insertar", _) => (vec![&entero, elemento], Tipo::Nada),
                    ("ordenar", _) => {
                        if !ordenable(elemento) {
                            return Err(Error::nuevo(
                                format!(
                                    "todavía no se puede ordenar una lista de {}",
                                    elemento.nombre()
                                ),
                                posicion,
                            ));
                        }
                        (vec![], Tipo::Nada)
                    }
                    ("invertir" | "limpiar", _) => (vec![], Tipo::Nada),
                    ("copiar", _) => (vec![], objeto.tipo.clone()),
                    ("posicion" | "contar", _) => (vec![elemento], Tipo::Entero),
                    ("tomar", _) => (vec![&entero], objeto.tipo.clone()),
                    _ => return Err(metodo_desconocido(&objeto.tipo, nombre, posicion)),
                }
            }
            (Tipo::Texto, metodo) => match (metodo, argumentos.len()) {
                ("minusculas" | "mayusculas" | "recortar", _) => (vec![], Tipo::Texto),
                ("separar", 0) => (vec![], lista_de_textos.clone()),
                ("separar", _) => (vec![&texto], lista_de_textos.clone()),
                ("reemplazar", _) => (vec![&texto, &texto], Tipo::Texto),
                ("empieza_con" | "termina_con", _) => (vec![&texto], Tipo::Booleano),
                ("buscar" | "contar", _) => (vec![&texto], Tipo::Entero),
                ("unir", _) => (vec![&lista_de_textos], Tipo::Texto),
                _ => return Err(metodo_desconocido(&objeto.tipo, nombre, posicion)),
            },
            (Tipo::Diccionario(clave, valor), metodo) => {
                let (clave, valor) = (&**clave, &**valor);
                match (metodo, argumentos.len()) {
                    ("obtener", 1) => (vec![clave], Tipo::Opcion(Box::new(valor.clone()))),
                    ("obtener", _) => (vec![clave, valor], valor.clone()),
                    ("claves", _) => (vec![], Tipo::Lista(Box::new(clave.clone()))),
                    ("valores", _) => (vec![], Tipo::Lista(Box::new(valor.clone()))),
                    ("quitar", _) => (vec![clave], valor.clone()),
                    ("limpiar", _) => (vec![], Tipo::Nada),
                    ("copiar", _) => (vec![], objeto.tipo.clone()),
                    _ => return Err(metodo_desconocido(&objeto.tipo, nombre, posicion)),
                }
            }
            (Tipo::Opcion(valor) | Tipo::Resultado(valor, _), metodo) => {
                let valor = &**valor;
                match (metodo, &objeto.tipo) {
                    ("es_algo" | "es_nada", Tipo::Opcion(_)) => (vec![], Tipo::Booleano),
                    ("es_ok" | "es_error", Tipo::Resultado(..)) => (vec![], Tipo::Booleano),
                    ("valor", _) => (vec![], valor.clone()),
                    ("valor_o", _) => (vec![valor], valor.clone()),
                    _ => return Err(metodo_desconocido(&objeto.tipo, nombre, posicion)),
                }
            }
            (otro, _) => return Err(metodo_desconocido(otro, nombre, posicion)),
        };
        if argumentos.len() != parametros.len() {
            return Err(Error::nuevo(
                format!(
                    "el método '{nombre}' recibe {} argumento{} y le diste {}",
                    parametros.len(),
                    if parametros.len() == 1 { "" } else { "s" },
                    argumentos.len()
                ),
                posicion,
            ));
        }
        let mut valores = Vec::new();
        for (argumento, tipo) in argumentos.iter().zip(parametros) {
            let valor = self.valor_con(argumento, Some(tipo))?;
            let valor = convertir(valor, tipo).map_err(|valor| {
                Error::nuevo(
                    format!(
                        "el método '{nombre}' espera un {} y le diste un {}",
                        tipo.nombre(),
                        valor.tipo.nombre()
                    ),
                    argumento.posicion(),
                )
            })?;
            valores.push(valor);
        }
        Ok(ir::Expresion {
            tipo: retorno,
            forma: FormaExpresion::Metodo {
                objeto: Box::new(objeto),
                metodo: canonico,
                argumentos: valores,
            },
        })
    }

    /// `lista.ordenar(por = x => clave, descendente = verdadero)`.
    fn ordenar_con(
        &mut self,
        lista: ir::Expresion,
        argumentos: &[ast::Argumento],
        posicion: Posicion,
    ) -> Result<ir::Expresion, Error> {
        let Tipo::Lista(elemento) = lista.tipo.clone() else {
            unreachable!("solo se ordena una Lista");
        };
        let mut clave = None;
        let mut descendente = None;
        for argumento in argumentos {
            match argumento.nombre.as_deref() {
                Some("por") => {
                    let ast::Expresion::Funcion {
                        parametros, cuerpo, ..
                    } = &argumento.valor
                    else {
                        return Err(Error::nuevo(
                            "por recibe una función anónima",
                            argumento.valor.posicion(),
                        )
                        .con_ayuda("por ejemplo: ordenar(por = p => p.edad)"));
                    };
                    let [parametro] = parametros.as_slice() else {
                        return Err(Error::nuevo(
                            "la función de por recibe un solo parámetro: cada elemento",
                            argumento.valor.posicion(),
                        )
                        .con_ayuda("por ejemplo: ordenar(por = p => p.edad)"));
                    };
                    self.ambitos
                        .push(HashMap::from([(parametro.clone(), (*elemento).clone())]));
                    let cuerpo_ir = self.valor(cuerpo);
                    self.ambitos.pop();
                    let cuerpo_ir = cuerpo_ir?;
                    if !ordenable(&cuerpo_ir.tipo) {
                        return Err(Error::nuevo(
                            format!(
                                "no se puede ordenar por un {}; la clave debe ser un número, un Texto o un Booleano",
                                cuerpo_ir.tipo.nombre()
                            ),
                            cuerpo.posicion(),
                        ));
                    }
                    clave = Some((parametro.clone(), Box::new(cuerpo_ir)));
                }
                Some("descendente") => {
                    descendente = Some(self.condicion(&argumento.valor)?);
                }
                Some(otro) => {
                    return Err(Error::nuevo(
                        format!("ordenar no tiene un argumento llamado '{otro}'"),
                        argumento.posicion,
                    )
                    .con_ayuda("los que tiene son: por, descendente"));
                }
                None => {
                    return Err(Error::nuevo(
                        "ordenar solo recibe argumentos con nombre",
                        argumento.posicion,
                    )
                    .con_ayuda(
                        "por ejemplo: ordenar(por = p => p.edad, descendente = verdadero)",
                    ));
                }
            }
        }
        if clave.is_none() && !ordenable(&elemento) {
            return Err(Error::nuevo(
                format!("una lista de {} se ordena con una clave", elemento.nombre()),
                posicion,
            )
            .con_ayuda("por ejemplo: ordenar(por = x => x.nombre)"));
        }
        let descendente = descendente.unwrap_or(ir::Expresion {
            tipo: Tipo::Booleano,
            forma: FormaExpresion::Booleano(false),
        });
        Ok(ir::Expresion {
            tipo: Tipo::Nada,
            forma: FormaExpresion::Ordenar {
                lista: Box::new(lista),
                clave,
                descendente: Box::new(descendente),
            },
        })
    }

    /// Las funciones integradas de la biblioteca estándar que no son palabras reservadas: un
    /// programa puede definir una función con el mismo nombre, y entonces gana la suya.
    fn integrada(
        &mut self,
        nombre: &str,
        argumentos: &[ast::Argumento],
        posicion: Posicion,
    ) -> Result<Option<ir::Expresion>, Error> {
        if !matches!(
            nombre,
            "max" | "min" | "abs" | "suma" | "redondear" | "ordenado" | "afirmar"
        ) {
            return Ok(None);
        }
        let escritos = sin_nombres(nombre, argumentos)?;
        let mut valores = Vec::new();
        for argumento in &escritos {
            valores.push(self.valor(argumento)?);
        }
        let ordenable = |tipo: &Tipo| matches!(tipo, Tipo::Entero | Tipo::Decimal | Tipo::Texto);
        let llamada = |funcion: &str, tipo: Tipo, argumentos: Vec<ir::Expresion>| {
            Ok(Some(ir::Expresion {
                tipo,
                forma: FormaExpresion::Biblioteca {
                    funcion: funcion.to_string(),
                    argumentos,
                },
            }))
        };
        let cantidad = valores.len();
        match (nombre, cantidad) {
            ("max" | "min", 0) => Err(Error::nuevo(
                format!("{nombre} necesita una lista o al menos dos valores"),
                posicion,
            )),
            ("max" | "min", 1) => {
                let lista = valores.remove(0);
                match &lista.tipo {
                    Tipo::Lista(elemento) if ordenable(elemento) => {
                        let elemento = (**elemento).clone();
                        let funcion = if nombre == "max" { "maximo" } else { "minimo" };
                        llamada(funcion, elemento, vec![lista])
                    }
                    otro => Err(Error::nuevo(
                        format!(
                            "{nombre} con un solo argumento recibe una lista de números o textos, no {}",
                            otro.nombre()
                        ),
                        posicion,
                    )),
                }
            }
            ("max" | "min", _) => {
                let tipo = valores[0].tipo.clone();
                if !ordenable(&tipo) || valores.iter().any(|v| v.tipo != tipo) {
                    return Err(Error::nuevo(
                        format!(
                            "los valores de {nombre} deben ser del mismo tipo: números o textos"
                        ),
                        posicion,
                    )
                    .con_ayuda(
                        "para mezclar Enteros y Decimales, convierte los Enteros con decimal(x)",
                    ));
                }
                let lista = ir::Expresion {
                    tipo: Tipo::Lista(Box::new(tipo.clone())),
                    forma: FormaExpresion::Lista(valores),
                };
                let funcion = if nombre == "max" { "maximo" } else { "minimo" };
                llamada(funcion, tipo, vec![lista])
            }
            ("afirmar", 1 | 2) => {
                if valores[0].tipo != Tipo::Booleano
                    || valores.get(1).is_some_and(|m| m.tipo != Tipo::Texto)
                {
                    return Err(Error::nuevo(
                        "afirmar recibe una condición y, si quieres, un mensaje: afirmar(x > 0, \"x debe ser positivo\")",
                        posicion,
                    ));
                }
                let funcion = if cantidad == 1 {
                    "afirmar"
                } else {
                    "afirmar_con"
                };
                llamada(funcion, Tipo::Nada, valores)
            }
            ("abs", 1) => match valores[0].tipo {
                Tipo::Entero => llamada("abs_entero", Tipo::Entero, valores),
                Tipo::Decimal => llamada("abs_decimal", Tipo::Decimal, valores),
                ref otro => Err(Error::nuevo(
                    format!("abs recibe un número, no {}", otro.nombre()),
                    posicion,
                )),
            },
            ("suma", 1) => match &valores[0].tipo {
                Tipo::Lista(elemento) if **elemento == Tipo::Entero => {
                    llamada("suma_enteros", Tipo::Entero, valores)
                }
                Tipo::Lista(elemento) if **elemento == Tipo::Decimal => {
                    llamada("suma_decimales", Tipo::Decimal, valores)
                }
                otro => Err(Error::nuevo(
                    format!("suma recibe una lista de números, no {}", otro.nombre()),
                    posicion,
                )),
            },
            ("redondear", 1) => match valores[0].tipo {
                Tipo::Entero => Ok(Some(valores.remove(0))),
                Tipo::Decimal => llamada("redondear", Tipo::Entero, valores),
                ref otro => Err(Error::nuevo(
                    format!("redondear recibe un número, no {}", otro.nombre()),
                    posicion,
                )),
            },
            ("redondear", 2) => {
                if valores[0].tipo != Tipo::Decimal || valores[1].tipo != Tipo::Entero {
                    return Err(Error::nuevo(
                        "redondear con dígitos recibe un Decimal y un Entero: redondear(x, 2)",
                        posicion,
                    ));
                }
                llamada("redondear_a", Tipo::Decimal, valores)
            }
            ("ordenado", 1) => match &valores[0].tipo {
                Tipo::Lista(elemento) if self::ordenable(elemento) => {
                    let tipo = valores[0].tipo.clone();
                    llamada("ordenado", tipo, valores)
                }
                otro => Err(Error::nuevo(
                    format!(
                        "ordenado recibe una lista de números, textos, Booleanos o tuplas de ellos, no {}",
                        otro.nombre()
                    ),
                    posicion,
                )),
            },
            _ => Err(Error::nuevo(
                format!("{nombre} no recibe {cantidad} argumentos"),
                posicion,
            )),
        }
    }

    /// Una función de `es::mate`, `es::tiempo` o `es::azar`.
    fn funcion_de_modulo(
        &mut self,
        modulo: &str,
        nombre: &str,
        argumentos: &[ast::Argumento],
        posicion: Posicion,
    ) -> Result<ir::Expresion, Error> {
        let canonico = sin_acentos(nombre);
        let decimal = Tipo::Decimal;
        let entero = Tipo::Entero;
        let visible = format!("{modulo}.{nombre}");
        let interno = format!("{modulo}_{canonico}");
        // Las de azar que reciben una lista son genéricas: su tipo sale del argumento.
        if modulo == "azar" && matches!(canonico.as_str(), "elegir" | "barajar") {
            let escritos = sin_nombres(&visible, argumentos)?;
            let [lista] = escritos.as_slice() else {
                return Err(Error::nuevo(
                    format!("{visible} recibe 1 argumento y le diste {}", escritos.len()),
                    posicion,
                ));
            };
            let lista = self.valor(lista)?;
            let Tipo::Lista(elemento) = &lista.tipo else {
                return Err(Error::nuevo(
                    format!("{visible} recibe una lista, no {}", lista.tipo.nombre()),
                    posicion,
                ));
            };
            let tipo = if canonico == "elegir" {
                (**elemento).clone()
            } else {
                Tipo::Nada
            };
            return Ok(ir::Expresion {
                tipo,
                forma: FormaExpresion::Biblioteca {
                    funcion: interno,
                    argumentos: vec![lista],
                },
            });
        }
        let (parametros, retorno): (Vec<Tipo>, Tipo) = match (modulo, canonico.as_str()) {
            ("mate", "raiz" | "seno" | "coseno" | "tangente" | "exp" | "log" | "log10") => {
                (vec![decimal.clone()], decimal)
            }
            ("mate", "piso" | "techo") => (vec![decimal], entero),
            ("tiempo", "ahora" | "reloj") => (vec![], decimal),
            ("tiempo", "dormir") => (vec![decimal], Tipo::Nada),
            ("azar", "semilla") => (vec![entero], Tipo::Nada),
            ("azar", "entero") => (vec![entero.clone(), entero.clone()], entero),
            ("azar", "decimal") => (vec![], decimal),
            ("json", "leer") => (
                vec![Tipo::Texto],
                Tipo::Resultado(
                    Box::new(Tipo::Enumeracion("Json".to_string())),
                    Box::new(Tipo::Texto),
                ),
            ),
            ("json", "escribir") => (vec![Tipo::Enumeracion("Json".to_string())], Tipo::Texto),
            _ => {
                let funciones = match modulo {
                    "mate" => {
                        "raíz, piso, techo, seno, coseno, tangente, exp, log, log10, y las constantes PI y E"
                    }
                    "tiempo" => "ahora, reloj, dormir",
                    "json" => "leer, escribir",
                    _ => "semilla, entero, decimal, elegir, barajar",
                };
                return Err(Error::nuevo(
                    format!("el módulo {modulo} no tiene la función '{nombre}'"),
                    posicion,
                )
                .con_ayuda(format!("sus funciones son: {funciones}")));
            }
        };
        self.biblioteca(
            &interno,
            &visible,
            argumentos,
            &parametros,
            retorno,
            posicion,
        )
    }

    /// Una llamada a la biblioteca estándar con una firma fija. `visible` es como se escribe
    /// en Culebra, para los mensajes.
    fn biblioteca(
        &mut self,
        funcion: &str,
        visible: &str,
        argumentos: &[ast::Argumento],
        parametros: &[Tipo],
        retorno: Tipo,
        posicion: Posicion,
    ) -> Result<ir::Expresion, Error> {
        let argumentos = sin_nombres(visible, argumentos)?;
        if argumentos.len() != parametros.len() {
            return Err(Error::nuevo(
                format!(
                    "{visible} recibe {} argumento{} y le diste {}",
                    parametros.len(),
                    if parametros.len() == 1 { "" } else { "s" },
                    argumentos.len()
                ),
                posicion,
            ));
        }
        let mut valores = Vec::new();
        for (k, (argumento, esperado)) in argumentos.iter().zip(parametros).enumerate() {
            let valor = self.valor(argumento)?;
            let valor = convertir(valor, esperado).map_err(|valor| {
                Error::nuevo(
                    format!(
                        "el argumento {} de {visible} debe ser {} y es {}",
                        k + 1,
                        esperado.nombre(),
                        valor.tipo.nombre()
                    ),
                    argumento.posicion(),
                )
            })?;
            valores.push(valor);
        }
        Ok(ir::Expresion {
            tipo: retorno,
            forma: FormaExpresion::Biblioteca {
                funcion: funcion.to_string(),
                argumentos: valores,
            },
        })
    }

    fn funcion_de_archivo(
        &mut self,
        nombre: &str,
        argumentos: &[ast::Argumento],
        posicion: Posicion,
    ) -> Result<ir::Expresion, Error> {
        let canonico = sin_acentos(nombre);
        let texto = Tipo::Texto;
        match canonico.as_str() {
            "escribir" | "agregar" => {
                return self.biblioteca(
                    &format!("archivo_{canonico}"),
                    &format!("archivo.{nombre}"),
                    argumentos,
                    &[texto.clone(), texto],
                    Tipo::Nada,
                    posicion,
                );
            }
            "existe" => {
                return self.biblioteca(
                    "archivo_existe",
                    "archivo.existe",
                    argumentos,
                    &[texto],
                    Tipo::Booleano,
                    posicion,
                );
            }
            "borrar" => {
                return self.biblioteca(
                    "archivo_borrar",
                    "archivo.borrar",
                    argumentos,
                    &[texto],
                    Tipo::Nada,
                    posicion,
                );
            }
            _ => {}
        }
        let retorno = match canonico.as_str() {
            "lineas" => Tipo::Lista(Box::new(Tipo::Texto)),
            "leer" => Tipo::Texto,
            _ => {
                return Err(Error::nuevo(
                    format!("el módulo archivo no tiene la función '{nombre}'"),
                    posicion,
                )
                .con_ayuda("sus funciones son: leer, líneas, escribir, agregar, existe, borrar"));
            }
        };
        let argumentos = sin_nombres(nombre, argumentos)?;
        let [ruta] = argumentos.as_slice() else {
            return Err(Error::nuevo(
                format!(
                    "archivo.{nombre} recibe 1 argumento y le diste {}",
                    argumentos.len()
                ),
                posicion,
            ));
        };
        let ruta_ir = self.valor(ruta)?;
        if ruta_ir.tipo != Tipo::Texto {
            return Err(Error::nuevo(
                format!(
                    "la ruta del archivo debe ser un Texto y es {}",
                    ruta_ir.tipo.nombre()
                ),
                ruta.posicion(),
            ));
        }
        Ok(ir::Expresion {
            tipo: retorno,
            forma: FormaExpresion::Archivo {
                funcion: canonico,
                argumentos: vec![ruta_ir],
            },
        })
    }

    fn buscar(&self, nombre: &str) -> Option<Tipo> {
        self.ambitos
            .iter()
            .rev()
            .find_map(|ambito| ambito.get(nombre).cloned())
    }

    fn declarar(&mut self, nombre: &str, tipo: Tipo) {
        if let Some(ambito) = self.ambitos.last_mut() {
            ambito.insert(nombre.to_string(), tipo);
        }
    }

    fn variable_desconocida(&self, nombre: &str, posicion: Posicion) -> Error {
        if let Some(tipo) = self.cerradas.get(nombre) {
            let ayuda = match valor_inicial(tipo) {
                Some(inicial) => format!(
                    "créala antes del bloque, por ejemplo {nombre} = {inicial}, y cámbiala dentro"
                ),
                None => "créala antes del bloque y cámbiala dentro".to_string(),
            };
            Error::nuevo(
                format!("la variable '{nombre}' solo existe dentro del bloque donde se creó"),
                posicion,
            )
            .con_ayuda(ayuda)
        } else if self.firmas.contains_key(nombre) || INTEGRADAS.contains(&nombre) {
            Error::nuevo(
                format!("'{nombre}' es una función, no una variable"),
                posicion,
            )
            .con_ayuda(format!("para llamarla escribe {nombre}(...)"))
        } else {
            let error = Error::nuevo(format!("no existe la variable '{nombre}'"), posicion);
            if let Some(culebra) = sugerencias::de_python(nombre) {
                return error.con_ayuda(format!("en Culebra se escribe {culebra}"));
            }
            let visibles: Vec<&str> = self
                .ambitos
                .iter()
                .flat_map(|ambito| ambito.keys().map(String::as_str))
                .collect();
            match sugerencias::parecido(nombre, visibles) {
                Some(parecido) => error.con_ayuda(format!("¿quisiste decir '{parecido}'?")),
                None => error,
            }
        }
    }

    fn funcion_desconocida(&self, nombre: &str, posicion: Posicion) -> Error {
        let error = Error::nuevo(format!("no existe la función '{nombre}'"), posicion);
        if self.buscar(nombre).is_some() {
            return Error::nuevo(
                format!("'{nombre}' es una variable, no una función"),
                posicion,
            )
            .con_ayuda(format!(
                "para usar su valor escribe {nombre}, sin paréntesis"
            ));
        }
        if let Some(culebra) = sugerencias::de_python(nombre) {
            return error.con_ayuda(format!("en Culebra se escribe {culebra}(...)"));
        }
        let candidatos = self
            .firmas
            .keys()
            .map(String::as_str)
            .chain(INTEGRADAS)
            .chain(self.definiciones.estructuras.keys().map(String::as_str));
        match sugerencias::parecido(nombre, candidatos) {
            Some(parecido) => error.con_ayuda(format!("¿quisiste decir '{parecido}'?")),
            None => error,
        }
    }
}

/// Las variables de un `para` (o comprensión) que recorre un valor de tipo `tipo`.
fn variables_de_recorrido(
    tipo: &Tipo,
    variables: &[String],
    posicion: Posicion,
) -> Result<Vec<(String, Tipo)>, Error> {
    match (tipo, variables) {
        (Tipo::Lista(elemento), [variable]) => Ok(vec![(variable.clone(), (**elemento).clone())]),
        (Tipo::Texto, [variable]) => Ok(vec![(variable.clone(), Tipo::Texto)]),
        (Tipo::Diccionario(clave, _), [variable]) => {
            Ok(vec![(variable.clone(), (**clave).clone())])
        }
        (Tipo::Diccionario(clave, valor), [primera, segunda]) => Ok(vec![
            (primera.clone(), (**clave).clone()),
            (segunda.clone(), (**valor).clone()),
        ]),
        (Tipo::Lista(elemento), variables) if matches!(&**elemento, Tipo::Tupla(t) if t.len() == variables.len()) => {
            let Tipo::Tupla(tipos) = &**elemento else {
                unreachable!("se revisó arriba");
            };
            Ok(variables.iter().cloned().zip(tipos.iter().cloned()).collect())
        }
        (Tipo::Lista(elemento), variables) if matches!(&**elemento, Tipo::Tupla(_)) => {
            let Tipo::Tupla(tipos) = &**elemento else {
                unreachable!("se revisó arriba");
            };
            Err(Error::nuevo(
                format!(
                    "cada elemento es una tupla de {} y hay {} variables",
                    tipos.len(),
                    variables.len()
                ),
                posicion,
            )
            .con_ayuda("escribe una variable por elemento de la tupla"))
        }
        (Tipo::Lista(_) | Tipo::Texto, _) => Err(Error::nuevo(
            "con dos variables, para recorre un Diccionario",
            posicion,
        )
        .con_ayuda("para una Lista usa una sola variable: para x en lista:, o una por elemento si es una lista de tuplas")),
        (otro, _) => Err(Error::nuevo(
            format!(
                "para recorre un rango, una Lista, un Texto o un Diccionario, y esto es {}",
                otro.nombre()
            ),
            posicion,
        )
        .con_ayuda(if *otro == Tipo::Entero {
            "para repetir algo n veces usa rango: para i en rango(n):"
        } else {
            "por ejemplo: para i en rango(10): o para x en lista:"
        })),
    }
}

/// Qué hacer cuando un valor no cabe en el tipo de una variable.
fn ayuda_de_conversion(esperado: &Tipo, recibido: &Tipo) -> String {
    match (esperado, recibido) {
        (Tipo::Entero, Tipo::Decimal) => {
            "para guardar un Decimal en un Entero conviértelo con entero(...); para dividir sin decimales usa //".to_string()
        }
        (Tipo::Texto, _) => "para convertir un valor en Texto usa texto(...)".to_string(),
        _ => "una variable conserva el tipo con el que se creó; usa otra variable o convierte el valor"
            .to_string(),
    }
}

/// Un valor con el que se puede crear una variable de ese tipo, para las sugerencias.
fn valor_inicial(tipo: &Tipo) -> Option<String> {
    Some(match tipo {
        Tipo::Entero => "0".to_string(),
        Tipo::Decimal => "0.0".to_string(),
        Tipo::Texto => "\"\"".to_string(),
        Tipo::Booleano => "falso".to_string(),
        Tipo::Lista(_) => format!("{}()", tipo.nombre()),
        Tipo::Opcion(_) => "nada".to_string(),
        Tipo::Diccionario(..) => format!("{}()", tipo.nombre()),
        Tipo::Nada
        | Tipo::Estructura(_)
        | Tipo::Enumeracion(_)
        | Tipo::Resultado(..)
        | Tipo::Tupla(_)
        | Tipo::Funcion(..) => {
            return None;
        }
    })
}

fn metodo_desconocido(tipo: &Tipo, nombre: &str, posicion: Posicion) -> Error {
    let disponibles: &str = match tipo {
        Tipo::Lista(_) => {
            "agregar, sacar, insertar, ordenar, invertir, limpiar, copiar, posicion, contar, tomar"
        }
        Tipo::Texto => {
            "minúsculas, mayúsculas, recortar, separar, reemplazar, empieza_con, termina_con, buscar, contar, unir"
        }
        Tipo::Opcion(_) => "es_algo, es_nada, valor, valor_o",
        Tipo::Diccionario(..) => "obtener, claves, valores, quitar, limpiar, copiar",
        Tipo::Resultado(..) => "es_ok, es_error, valor, valor_o",
        _ => {
            return Error::nuevo(format!("un {} no tiene métodos", tipo.nombre()), posicion);
        }
    };
    let error = Error::nuevo(
        format!("{} no tiene el método '{nombre}'", tipo.nombre()),
        posicion,
    );
    let metodos = disponibles.split(", ");
    if let Some(culebra) = sugerencias::de_python(nombre)
        && disponibles.split(", ").any(|m| m == culebra)
    {
        return error.con_ayuda(format!("en Culebra se escribe {culebra}"));
    }
    match sugerencias::parecido(nombre, metodos) {
        Some(parecido) => error.con_ayuda(format!("¿quisiste decir '{parecido}'?")),
        None => error.con_ayuda(format!("los métodos disponibles son: {disponibles}")),
    }
}

/// Las funciones y métodos integrados no reciben argumentos con nombre.
fn sin_nombres<'a>(
    nombre: &str,
    argumentos: &'a [ast::Argumento],
) -> Result<Vec<&'a ast::Expresion>, Error> {
    argumentos
        .iter()
        .map(|argumento| match &argumento.nombre {
            None => Ok(&argumento.valor),
            Some(_) => Err(Error::nuevo(
                format!("'{nombre}' no recibe argumentos con nombre"),
                argumento.posicion,
            )
            .con_ayuda("escribe solo el valor")),
        })
        .collect()
}

/// Los métodos integrados aceptan su nombre con o sin acentos: `minúsculas` o `minusculas`.
fn contiene_funcion(tipo: &Tipo) -> bool {
    match tipo {
        Tipo::Funcion(..) => true,
        Tipo::Lista(t) | Tipo::Opcion(t) => contiene_funcion(t),
        Tipo::Resultado(a, b) | Tipo::Diccionario(a, b) => {
            contiene_funcion(a) || contiene_funcion(b)
        }
        Tipo::Tupla(elementos) => elementos.iter().any(contiene_funcion),
        _ => false,
    }
}

/// Una función no se puede mostrar: no tiene una forma de texto que Rust y Python compartan.
fn mostrable(valor: &ir::Expresion, posicion: Posicion) -> Result<(), Error> {
    if contiene_funcion(&valor.tipo) {
        return Err(Error::nuevo(
            format!(
                "un valor de tipo {} no se puede mostrar",
                valor.tipo.nombre()
            ),
            posicion,
        )
        .con_ayuda("una función no tiene texto; muestra lo que regresa al llamarla"));
    }
    Ok(())
}

/// Las variables de una función que una función anónima puede capturar: los parámetros que
/// nunca se reasignan y las variables que se asignan una sola vez, en el nivel principal
/// del cuerpo. Con eso, copiarlas al crear la función anónima da lo mismo que en Python,
/// donde la función lee la variable cuando corre.
fn capturables(funcion: &ast::Funcion) -> HashSet<String> {
    fn contar(sentencias: &[ast::Sentencia], conteo: &mut HashMap<String, usize>) {
        fn sumar(conteo: &mut HashMap<String, usize>, nombre: &str, veces: usize) {
            *conteo.entry(nombre.to_string()).or_default() += veces;
        }
        for sentencia in sentencias {
            match sentencia {
                ast::Sentencia::Asignacion { destino, .. } => {
                    if let ast::Destino::Variable(nombre) = destino.as_ref() {
                        sumar(conteo, nombre, 1);
                    }
                }
                ast::Sentencia::Desempacar { nombres, .. } => {
                    for nombre in nombres {
                        sumar(conteo, nombre, 1);
                    }
                }
                ast::Sentencia::Para {
                    variables, cuerpo, ..
                } => {
                    for variable in variables {
                        sumar(conteo, variable, 2);
                    }
                    contar(cuerpo, conteo);
                }
                ast::Sentencia::Si { ramas, sino, .. } => {
                    for (_, cuerpo) in ramas {
                        contar(cuerpo, conteo);
                    }
                    if let Some(cuerpo) = sino {
                        contar(cuerpo, conteo);
                    }
                }
                ast::Sentencia::Mientras { cuerpo, .. } => contar(cuerpo, conteo),
                ast::Sentencia::Coincidir { casos, .. } => {
                    for caso in casos {
                        if let ast::Patron::Variante { enlaces, .. } = &caso.patron {
                            for enlace in enlaces.iter().flatten() {
                                sumar(conteo, enlace, 2);
                            }
                        }
                        contar(&caso.cuerpo, conteo);
                    }
                }
                _ => {}
            }
        }
    }
    let mut conteo = HashMap::new();
    contar(&funcion.cuerpo, &mut conteo);
    let mut principales = HashSet::new();
    for sentencia in &funcion.cuerpo {
        match sentencia {
            ast::Sentencia::Asignacion { destino, .. } => {
                if let ast::Destino::Variable(nombre) = destino.as_ref() {
                    principales.insert(nombre.clone());
                }
            }
            ast::Sentencia::Desempacar { nombres, .. } => {
                principales.extend(nombres.iter().cloned())
            }
            _ => {}
        }
    }
    let mut resultado: HashSet<String> = funcion
        .parametros
        .iter()
        .filter(|p| !conteo.contains_key(&p.nombre))
        .map(|p| p.nombre.clone())
        .collect();
    resultado.extend(
        principales
            .into_iter()
            .filter(|nombre| conteo.get(nombre) == Some(&1)),
    );
    resultado
}

fn constante_ocupada(nombre: &str, posicion: Posicion) -> Error {
    Error::nuevo(format!("'{nombre}' es una constante"), posicion)
        .con_ayuda("una constante no cambia; usa otro nombre para la variable")
}

/// Dónde deja de ser constante una expresión: una llamada, una variable que no es una
/// constante de arriba, una lista. `None` si se puede calcular sin correr el programa.
fn no_constante(
    expresion: &ast::Expresion,
    constantes: &HashMap<String, (ir::Expresion, Posicion)>,
) -> Option<Posicion> {
    match expresion {
        ast::Expresion::Entero { .. }
        | ast::Expresion::Decimal { .. }
        | ast::Expresion::Booleano { .. } => None,
        ast::Expresion::Texto { partes, .. } => partes.iter().find_map(|parte| match parte {
            ast::ParteTexto::Literal(_) => None,
            ast::ParteTexto::Expresion(expresion) | ast::ParteTexto::Formateada(expresion, ..) => {
                no_constante(expresion, constantes)
            }
        }),
        ast::Expresion::Variable { nombre, posicion } => {
            (!constantes.contains_key(nombre)).then_some(*posicion)
        }
        ast::Expresion::Binaria {
            izquierda, derecha, ..
        } => no_constante(izquierda, constantes).or_else(|| no_constante(derecha, constantes)),
        ast::Expresion::Unaria { operando, .. } => no_constante(operando, constantes),
        otra => Some(otra.posicion()),
    }
}

fn sin_acentos(nombre: &str) -> String {
    nombre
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

fn tipo_escrito(tipo: &ast::TipoEscrito, definiciones: &Definiciones) -> Result<Tipo, Error> {
    let sin_argumentos = |resultado: Tipo| {
        if tipo.argumentos.is_empty() {
            Ok(resultado)
        } else {
            Err(Error::nuevo(
                format!("el tipo {} no lleva tipos entre corchetes", tipo.nombre),
                tipo.posicion,
            ))
        }
    };
    let argumentos = |cantidad: usize, ejemplo: &str| -> Result<Vec<Tipo>, Error> {
        if tipo.argumentos.len() != cantidad {
            let cuantos = if cantidad == 1 {
                "exactamente un tipo".to_string()
            } else {
                format!("{cantidad} tipos")
            };
            return Err(Error::nuevo(
                format!("{} lleva {cuantos} entre corchetes", tipo.nombre),
                tipo.posicion,
            )
            .con_ayuda(format!("por ejemplo: {ejemplo}")));
        }
        tipo.argumentos
            .iter()
            .map(|argumento| tipo_escrito(argumento, definiciones))
            .collect()
    };
    match tipo.nombre.as_str() {
        "Entero" => sin_argumentos(Tipo::Entero),
        "Decimal" => sin_argumentos(Tipo::Decimal),
        "Texto" => sin_argumentos(Tipo::Texto),
        "Booleano" => sin_argumentos(Tipo::Booleano),
        "Lista" => {
            let [elemento] = <[Tipo; 1]>::try_from(argumentos(1, "Lista[Entero]")?)
                .unwrap_or_else(|_| unreachable!("se revisó la cantidad"));
            Ok(Tipo::Lista(Box::new(elemento)))
        }
        "Opción" | "Opcion" => {
            let [valor] = <[Tipo; 1]>::try_from(argumentos(1, "Opción[Entero]")?)
                .unwrap_or_else(|_| unreachable!("se revisó la cantidad"));
            Ok(Tipo::Opcion(Box::new(valor)))
        }
        "Resultado" => {
            let [valor, error] = <[Tipo; 2]>::try_from(argumentos(2, "Resultado[Entero, Texto]")?)
                .unwrap_or_else(|_| unreachable!("se revisó la cantidad"));
            if contiene_funcion(&valor) || contiene_funcion(&error) {
                return Err(Error::nuevo(
                    "un Resultado todavía no puede llevar una Función",
                    tipo.posicion,
                ));
            }
            Ok(Tipo::Resultado(Box::new(valor), Box::new(error)))
        }
        "Función" | "Funcion" => {
            let Some((retorno, parametros)) = tipo.argumentos.split_last() else {
                return Err(Error::nuevo(
                    "Función lleva entre corchetes los tipos de sus parámetros y, al final, el que regresa",
                    tipo.posicion,
                )
                .con_ayuda("por ejemplo: Función[Entero, Entero], o Función[Texto, Nada] si no regresa nada"));
            };
            let retorno = if retorno.nombre == "Nada" && retorno.argumentos.is_empty() {
                Tipo::Nada
            } else {
                tipo_escrito(retorno, definiciones)?
            };
            Ok(Tipo::Funcion(
                parametros
                    .iter()
                    .map(|p| tipo_escrito(p, definiciones))
                    .collect::<Result<_, _>>()?,
                Box::new(retorno),
            ))
        }
        "Tupla" => {
            if tipo.argumentos.is_empty() {
                return Err(Error::nuevo(
                    "Tupla lleva el tipo de cada elemento entre corchetes",
                    tipo.posicion,
                )
                .con_ayuda("por ejemplo: Tupla[Entero, Texto]"));
            }
            Ok(Tipo::Tupla(
                tipo.argumentos
                    .iter()
                    .map(|argumento| tipo_escrito(argumento, definiciones))
                    .collect::<Result<_, _>>()?,
            ))
        }
        "Diccionario" => {
            let [clave, valor] =
                <[Tipo; 2]>::try_from(argumentos(2, "Diccionario[Texto, Entero]")?)
                    .unwrap_or_else(|_| unreachable!("se revisó la cantidad"));
            validar_clave(&clave, tipo.posicion)?;
            Ok(Tipo::Diccionario(Box::new(clave), Box::new(valor)))
        }
        nombre if definiciones.estructuras.contains_key(nombre) => {
            sin_argumentos(Tipo::Estructura(nombre.to_string()))
        }
        nombre if definiciones.enumeraciones.contains_key(nombre) => {
            sin_argumentos(Tipo::Enumeracion(nombre.to_string()))
        }
        otro => {
            let error = Error::nuevo(format!("no conozco el tipo '{otro}'"), tipo.posicion);
            if let Some(culebra) = sugerencias::tipo_de_python(otro) {
                return Err(error.con_ayuda(format!("en Culebra se escribe {culebra}")));
            }
            let candidatos = TIPOS_INTEGRADOS
                .iter()
                .copied()
                .chain(definiciones.estructuras.keys().map(String::as_str))
                .chain(definiciones.enumeraciones.keys().map(String::as_str));
            Err(match sugerencias::parecido(otro, candidatos) {
                Some(parecido) => error.con_ayuda(format!("¿quisiste decir '{parecido}'?")),
                None => error.con_ayuda("los tipos disponibles son Entero, Decimal, Texto, Booleano, Lista[...], Opción[...], Resultado[...] y los tipos de tu programa"),
            })
        }
    }
}

/// Solo los valores que se comparan exactamente sirven como clave de un diccionario.
fn validar_clave(tipo: &Tipo, posicion: Posicion) -> Result<(), Error> {
    fn sirve(tipo: &Tipo) -> bool {
        match tipo {
            Tipo::Entero | Tipo::Texto | Tipo::Booleano => true,
            Tipo::Tupla(elementos) => elementos.iter().all(sirve),
            _ => false,
        }
    }
    if sirve(tipo) {
        Ok(())
    } else {
        Err(Error::nuevo(
            format!(
                "{} {} no puede ser clave de un diccionario",
                if matches!(tipo, Tipo::Tupla(_)) {
                    "una"
                } else {
                    "un"
                },
                tipo.nombre()
            ),
            posicion,
        )
        .con_ayuda("las claves pueden ser Entero, Texto, Booleano o una Tupla de ellos"))
    }
}

/// Las firmas declaradas bajo `usar rust::nombre`. Solo pasan por la frontera los tipos que
/// tienen un equivalente directo en Rust: números, Texto y Booleano.
fn firmas_externas(
    nombre: &str,
    uso: &ast::Uso,
    definiciones: &Definiciones,
) -> Result<HashMap<String, Firma>, Error> {
    let valido = nombre
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if !valido {
        return Err(
            Error::nuevo(format!("'{nombre}' no es un nombre de crate"), uso.posicion)
                .con_ayuda("los crates se nombran en minúsculas y sin acentos, como strsim"),
        );
    }
    let frontera = |tipo: &Tipo| {
        matches!(
            tipo,
            Tipo::Entero | Tipo::Decimal | Tipo::Texto | Tipo::Booleano
        )
    };
    let mut firmas = HashMap::new();
    for funcion in &uso.funciones {
        let mut parametros = Vec::new();
        for parametro in &funcion.parametros {
            let tipo = tipo_escrito(&parametro.tipo, definiciones)?;
            if !frontera(&tipo) {
                return Err(Error::nuevo(
                    format!(
                        "un parámetro de una función de crate no puede ser {}",
                        tipo.nombre()
                    ),
                    parametro.posicion,
                )
                .con_ayuda("por ahora solo pasan Entero, Decimal, Texto y Booleano"));
            }
            parametros.push((parametro.nombre.clone(), tipo));
        }
        let retorno = match &funcion.retorno {
            Some(tipo) => tipo_escrito(tipo, definiciones)?,
            None => Tipo::Nada,
        };
        if retorno != Tipo::Nada && !frontera(&retorno) {
            return Err(Error::nuevo(
                format!(
                    "una función de crate no puede regresar {}",
                    retorno.nombre()
                ),
                funcion.posicion,
            )
            .con_ayuda("por ahora solo pasan Entero, Decimal, Texto y Booleano"));
        }
        let firma = Firma {
            parametros,
            retorno,
            posicion: funcion.posicion,
        };
        if firmas.insert(funcion.nombre.clone(), firma).is_some() {
            return Err(Error::nuevo(
                format!("la función '{}' ya está declarada", funcion.nombre),
                funcion.posicion,
            ));
        }
    }
    Ok(firmas)
}

/// Revisa un formato de texto (`{x:.2f}`): el subconjunto del de Python
/// `[[relleno]alineación][signo][0][ancho][,|_][.precisión][tipo]`, con los tipos d, f, e, %
/// y s. Devuelve el mensaje y la ayuda si no es válido para el tipo del valor.
fn validar_formato(formato: &str, tipo: &Tipo) -> Result<(), (String, String)> {
    let caracteres: Vec<char> = formato.chars().collect();
    let mut i = 0;
    let es_alineacion = |c: char| matches!(c, '<' | '>' | '^');
    if caracteres.len() >= 2 && es_alineacion(caracteres[1]) {
        i = 2;
    } else if caracteres.first().is_some_and(|c| es_alineacion(*c)) {
        i = 1;
    }
    let mut signo = false;
    if caracteres
        .get(i)
        .is_some_and(|c| matches!(c, '+' | '-' | ' '))
    {
        signo = true;
        i += 1;
    }
    let mut cero = false;
    if caracteres.get(i) == Some(&'0') {
        cero = true;
        i += 1;
    }
    while caracteres.get(i).is_some_and(char::is_ascii_digit) {
        i += 1;
    }
    let mut agrupar = false;
    if caracteres.get(i).is_some_and(|c| matches!(c, ',' | '_')) {
        agrupar = true;
        i += 1;
    }
    let mut precision = false;
    if caracteres.get(i) == Some(&'.') {
        i += 1;
        let inicio = i;
        while caracteres.get(i).is_some_and(char::is_ascii_digit) {
            i += 1;
        }
        if i == inicio {
            return Err((
                format!("al formato '{formato}' le falta el número después del punto"),
                "por ejemplo {x:.2f} para dos decimales".to_string(),
            ));
        }
        precision = true;
    }
    let tipo_formato = caracteres.get(i).copied();
    if tipo_formato.is_some() {
        i += 1;
    }
    let ayuda_general = "el formato es como en Python: {x:.2f}, {x:>8}, {n:,}, {p:.1%}".to_string();
    if i != caracteres.len() || tipo_formato.is_some_and(|t| !"dfe%s".contains(t)) {
        return Err((format!("no entiendo el formato '{formato}'"), ayuda_general));
    }
    let numero = matches!(tipo, Tipo::Entero | Tipo::Decimal);
    let problema = match (tipo_formato, tipo) {
        (Some('d'), Tipo::Entero) => None,
        (Some('d'), _) => Some("el formato d es para Enteros"),
        (Some('f' | 'e' | '%'), _) if numero => None,
        (Some('f' | 'e' | '%'), _) => Some("los formatos f, e y % son para números"),
        (Some('s'), Tipo::Texto) => None,
        (Some('s'), _) => Some("el formato s es para Textos"),
        (None, _) if precision => Some("con precisión hace falta el tipo: .2f para dos decimales"),
        (None, _) if !numero && (signo || cero || agrupar) => {
            Some("el signo, el 0 y los separadores son para números")
        }
        _ => None,
    };
    match problema {
        Some(problema) => Err((
            format!(
                "el formato '{formato}' no sirve para un {}: {problema}",
                tipo.nombre()
            ),
            ayuda_general,
        )),
        None => Ok(()),
    }
}

/// Convierte un valor al tipo esperado cuando la conversión es segura (de `Entero` a
/// `Decimal`). Si los tipos no son compatibles, devuelve el valor sin cambios como error.
#[allow(clippy::result_large_err)]
fn convertir(valor: ir::Expresion, esperado: &Tipo) -> Result<ir::Expresion, ir::Expresion> {
    match (&valor.tipo, esperado) {
        (actual, esperado) if actual == esperado => Ok(valor),
        (Tipo::Entero, Tipo::Decimal) => Ok(a_decimal(valor)),
        _ => Err(valor),
    }
}

fn a_decimal(valor: ir::Expresion) -> ir::Expresion {
    match valor.tipo {
        Tipo::Decimal => valor,
        _ => ir::Expresion {
            tipo: Tipo::Decimal,
            forma: FormaExpresion::ADecimal(Box::new(valor)),
        },
    }
}

/// Los tipos que tienen orden: números, textos, Booleanos y tuplas de ellos.
fn ordenable(tipo: &Tipo) -> bool {
    match tipo {
        Tipo::Entero | Tipo::Decimal | Tipo::Texto | Tipo::Booleano => true,
        Tipo::Tupla(elementos) => elementos.iter().all(ordenable),
        _ => false,
    }
}

fn binaria(
    operador: OperadorBinario,
    izquierda: ir::Expresion,
    derecha: ir::Expresion,
    posicion: Posicion,
) -> Result<ir::Expresion, Error> {
    use OperadorBinario as O;
    let (a, b) = (izquierda.tipo.clone(), derecha.tipo.clone());
    let ambos_numeros = a.es_numero() && b.es_numero();
    let construir = |tipo: Tipo, izquierda: ir::Expresion, derecha: ir::Expresion| ir::Expresion {
        tipo,
        forma: FormaExpresion::Binaria {
            operador,
            izquierda: Box::new(izquierda),
            derecha: Box::new(derecha),
        },
    };
    // Si uno de los dos es Decimal, el otro se convierte, como en Python.
    let numerica =
        |tipo_resultado_entero: Tipo, izquierda: ir::Expresion, derecha: ir::Expresion| {
            if izquierda.tipo == Tipo::Entero && derecha.tipo == Tipo::Entero {
                construir(tipo_resultado_entero, izquierda, derecha)
            } else {
                let tipo = if tipo_resultado_entero == Tipo::Booleano {
                    Tipo::Booleano
                } else {
                    Tipo::Decimal
                };
                construir(tipo, a_decimal(izquierda), a_decimal(derecha))
            }
        };

    let resultado = match operador {
        O::En | O::NoEn if contiene_funcion(&b) => None,
        O::En | O::NoEn => match &b {
            Tipo::Lista(elemento) | Tipo::Diccionario(elemento, _) => {
                match convertir(izquierda, elemento) {
                    Ok(izquierda) => Some(construir(Tipo::Booleano, izquierda, derecha)),
                    Err(_) => None,
                }
            }
            Tipo::Texto if a == Tipo::Texto => Some(construir(Tipo::Booleano, izquierda, derecha)),
            _ => None,
        },
        O::Suma if a == Tipo::Texto && b == Tipo::Texto => {
            Some(construir(Tipo::Texto, izquierda, derecha))
        }
        O::Suma | O::Resta | O::Multiplicacion | O::DivisionEntera | O::Residuo | O::Potencia
            if ambos_numeros =>
        {
            Some(numerica(Tipo::Entero, izquierda, derecha))
        }
        O::Division if ambos_numeros => Some(construir(
            Tipo::Decimal,
            a_decimal(izquierda),
            a_decimal(derecha),
        )),
        _ if operador.es_comparacion() && ambos_numeros => {
            Some(numerica(Tipo::Booleano, izquierda, derecha))
        }
        _ if operador.es_comparacion() && a == Tipo::Texto && b == Tipo::Texto => {
            Some(construir(Tipo::Booleano, izquierda, derecha))
        }
        // Las tuplas se comparan elemento por elemento, como en Python.
        _ if operador.es_comparacion()
            && a == b
            && matches!(a, Tipo::Tupla(_))
            && ordenable(&a) =>
        {
            Some(construir(Tipo::Booleano, izquierda, derecha))
        }
        O::Igual | O::Distinto
            if a == b
                && !a.es_numero()
                && a != Tipo::Texto
                && a != Tipo::Nada
                && !contiene_funcion(&a) =>
        {
            Some(construir(Tipo::Booleano, izquierda, derecha))
        }
        O::Y | O::O if a == Tipo::Booleano && b == Tipo::Booleano => {
            Some(construir(Tipo::Booleano, izquierda, derecha))
        }
        _ => None,
    };

    resultado.ok_or_else(|| {
        let mut error = Error::nuevo(
            format!("no puedo usar '{}' con {} y {}", operador.simbolo(), a.nombre(), b.nombre()),
            posicion,
        );
        if operador == O::Suma && (a == Tipo::Texto || b == Tipo::Texto) {
            error = error.con_ayuda("para unir un texto con un número, conviértelo con texto(...) o usa llaves: \"total: {x}\"");
        } else if matches!(operador, O::Y | O::O) {
            error = error.con_ayuda("y y o unen condiciones Booleanas, por ejemplo: x > 0 y x < 10");
        } else if matches!(operador, O::En | O::NoEn) {
            error = error.con_ayuda("en busca un elemento en una Lista, una clave en un Diccionario o un texto dentro de otro Texto");
        }
        error
    })
}

/// Si cada camino del bloque termina en `regresa`. Es conservadora: un `mientras` nunca
/// cuenta, aunque su condición sea siempre verdadera.
fn siempre_regresa(cuerpo: &[ir::Sentencia]) -> bool {
    cuerpo.iter().any(|sentencia| match &sentencia.forma {
        FormaSentencia::Regresa(_) => true,
        FormaSentencia::Si {
            ramas,
            sino: Some(sino),
        } => ramas.iter().all(|(_, cuerpo)| siempre_regresa(cuerpo)) && siempre_regresa(sino),
        // Un coincidir revisado siempre cubre todos los valores.
        FormaSentencia::Coincidir { casos, .. } => {
            casos.iter().all(|(_, cuerpo)| siempre_regresa(cuerpo))
        }
        _ => false,
    })
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::{lexico, sintactico};

    fn revisar_fuente(fuente: &str) -> Result<ir::Programa, Error> {
        revisar(&sintactico::analizar(&lexico::analizar(fuente)?)?)
    }

    fn error(fuente: &str) -> String {
        revisar_fuente(fuente).unwrap_err().mensaje
    }

    fn en_principal(cuerpo: &str) -> String {
        format!("función principal():\n{cuerpo}")
    }

    #[test]
    fn programa_valido() {
        let fuente = "función doble(n: Entero) -> Entero:\n    regresa n * 2\nfunción principal():\n    x = doble(4)\n    imprimir(x)\n";
        assert!(revisar_fuente(fuente).is_ok());
    }

    #[test]
    fn falta_principal() {
        assert_eq!(
            error("función otra():\n    imprimir(\"x\")\n"),
            "el programa no tiene función principal"
        );
    }

    #[test]
    fn principal_con_parametros() {
        assert_eq!(
            error("función principal(a: Entero):\n    imprimir(a)\n"),
            "la función principal no recibe parámetros ni regresa valores"
        );
    }

    #[test]
    fn funcion_repetida() {
        let fuente = "función principal():\n    imprimir(\"a\")\nfunción principal():\n    imprimir(\"b\")\n";
        assert_eq!(error(fuente), "la función 'principal' ya existe");
    }

    #[test]
    fn nombre_de_funcion_integrada() {
        assert_eq!(
            error("función texto():\n    regresa\n"),
            "'texto' ya es una función de Culebra"
        );
    }

    #[test]
    fn tipo_desconocido() {
        assert_eq!(
            error("función f(a: Numero):\n    regresa\n"),
            "no conozco el tipo 'Numero'"
        );
    }

    #[test]
    fn variable_inexistente() {
        assert_eq!(
            error(&en_principal("    imprimir(x)\n")),
            "no existe la variable 'x'"
        );
    }

    #[test]
    fn variable_fuera_de_su_bloque() {
        let cuerpo = "    si verdadero:\n        x = 1\n    imprimir(x)\n";
        assert_eq!(
            error(&en_principal(cuerpo)),
            "la variable 'x' solo existe dentro del bloque donde se creó"
        );
    }

    #[test]
    fn cambiar_el_tipo_de_una_variable() {
        let cuerpo = "    x = 1\n    x = \"uno\"\n";
        assert_eq!(
            error(&en_principal(cuerpo)),
            "la variable 'x' es Entero y le quieres guardar un Texto"
        );
    }

    #[test]
    fn un_entero_cabe_en_un_decimal() {
        assert!(revisar_fuente(&en_principal("    x = 1.5\n    x = 2\n")).is_ok());
    }

    #[test]
    fn suma_de_texto_y_numero() {
        assert_eq!(
            error(&en_principal("    x = \"a\" + 1\n")),
            "no puedo usar '+' con Texto y Entero"
        );
    }

    #[test]
    fn la_division_siempre_da_decimal() {
        let programa = revisar_fuente(&en_principal("    x = 7 / 2\n")).unwrap();
        let FormaSentencia::Declarar { tipo, .. } = &programa.funciones[0].cuerpo[0].forma else {
            panic!("debería declarar x");
        };
        assert_eq!(*tipo, Tipo::Decimal);
    }

    #[test]
    fn condicion_que_no_es_booleana() {
        assert_eq!(
            error(&en_principal("    si 1:\n        imprimir(1)\n")),
            "una condición debe ser Booleano y esta es Entero"
        );
    }

    #[test]
    fn romper_fuera_de_un_ciclo() {
        assert_eq!(
            error(&en_principal("    romper\n")),
            "romper solo se puede usar dentro de un mientras o un para"
        );
    }

    #[test]
    fn falta_regresa_en_un_camino() {
        let fuente = "función signo(n: Entero) -> Entero:\n    si n > 0:\n        regresa 1\nfunción principal():\n    imprimir(signo(1))\n";
        assert_eq!(
            error(fuente),
            "la función 'signo' no regresa un Entero en todos los caminos"
        );
    }

    #[test]
    fn si_con_sino_que_regresan_ambos_es_valido() {
        let fuente = "función signo(n: Entero) -> Entero:\n    si n > 0:\n        regresa 1\n    sino:\n        regresa -1\nfunción principal():\n    imprimir(signo(1))\n";
        assert!(revisar_fuente(fuente).is_ok());
    }

    #[test]
    fn usar_una_funcion_sin_valor() {
        let fuente =
            "función saludar():\n    imprimir(\"hola\")\nfunción principal():\n    x = saludar()\n";
        assert_eq!(
            error(fuente),
            "la función 'saludar' no regresa ningún valor"
        );
    }

    #[test]
    fn argumentos_de_mas() {
        let fuente = "función f(a: Entero):\n    imprimir(a)\nfunción principal():\n    f(1, 2)\n";
        assert_eq!(error(fuente), "'f' recibe 1 argumento y le diste 2");
    }

    #[test]
    fn argumento_de_otro_tipo() {
        let fuente =
            "función f(a: Entero):\n    imprimir(a)\nfunción principal():\n    f(\"uno\")\n";
        assert_eq!(
            error(fuente),
            "el parámetro 'a' de 'f' es Entero y le diste un Texto"
        );
    }

    #[test]
    fn valor_suelto() {
        assert_eq!(error(&en_principal("    1 + 2\n")), "este valor no se usa");
    }

    #[test]
    fn rango_fuera_de_para() {
        assert_eq!(
            error(&en_principal("    x = rango(3)\n")),
            "rango solo se puede usar en un para"
        );
    }

    const PUNTO: &str = "estructura Punto:\n    x: Decimal\n    z: Decimal\n";

    #[test]
    fn estructura_con_nombre_de_tipo() {
        assert_eq!(
            error("estructura Lista:\n    x: Entero\nfunción principal():\n    regresa\n"),
            "'Lista' ya es un nombre de Culebra"
        );
    }

    #[test]
    fn estructura_que_usa_otra_definida_despues() {
        let fuente = "estructura A:\n    b: Lista[B]\nestructura B:\n    x: Entero\nfunción principal():\n    a = A(Lista[B]())\n    imprimir(a)\n";
        assert!(revisar_fuente(fuente).is_ok());
    }

    #[test]
    fn falta_un_campo_con_nombre() {
        let fuente = format!("{PUNTO}función principal():\n    p = Punto(x = 1)\n");
        assert_eq!(error(&fuente), "a 'Punto' le falta el campo 'z'");
    }

    #[test]
    fn campo_con_nombre_desconocido() {
        let fuente = format!("{PUNTO}función principal():\n    p = Punto(x = 1, w = 2)\n");
        assert_eq!(error(&fuente), "'Punto' no tiene un campo llamado 'w'");
    }

    #[test]
    fn argumento_sin_nombre_despues_de_uno_con_nombre() {
        let fuente = format!("{PUNTO}función principal():\n    p = Punto(x = 1, 2)\n");
        assert_eq!(
            error(&fuente),
            "un argumento sin nombre no puede ir después de uno con nombre"
        );
    }

    #[test]
    fn la_lista_vacia_toma_el_tipo_del_parametro() {
        let fuente = "función f(l: Lista[Texto]) -> Entero:\n    regresa longitud(l)\nfunción principal():\n    imprimir(f([]))\n";
        assert!(revisar_fuente(fuente).is_ok());
    }

    #[test]
    fn no_se_cambia_una_letra_de_un_texto() {
        assert_eq!(
            error(&en_principal("    t = \"abc\"\n    t[0] = \"x\"\n")),
            "un Texto no se puede cambiar letra por letra"
        );
    }

    #[test]
    fn listas_de_tipos_distintos_no_se_comparan() {
        assert_eq!(
            error(&en_principal("    imprimir([1] == [\"a\"])\n")),
            "no puedo usar '==' con Lista[Entero] y Lista[Texto]"
        );
    }

    #[test]
    fn metodo_con_acentos_o_sin_ellos() {
        assert!(
            revisar_fuente(&en_principal(
                "    imprimir(\"A\".minúsculas(), \"A\".minusculas())\n"
            ))
            .is_ok()
        );
    }

    const FORMA: &str = "enumeración Forma:\n    Circulo(radio: Decimal)\n    Vacio\n";

    #[test]
    fn variante_sin_datos_con_parentesis() {
        let fuente = format!("{FORMA}función principal():\n    f = Forma.Vacio()\n");
        assert_eq!(error(&fuente), "Forma.Vacio no lleva datos");
    }

    #[test]
    fn variante_con_datos_sin_parentesis() {
        let fuente = format!("{FORMA}función principal():\n    f = Forma.Circulo\n");
        assert_eq!(error(&fuente), "Forma.Circulo lleva datos");
    }

    #[test]
    fn caso_con_datos_de_mas() {
        let fuente = format!(
            "{FORMA}función principal():\n    coincidir Forma.Vacio:\n        caso Circulo(r, s):\n            regresa\n        caso _:\n            regresa\n"
        );
        assert_eq!(error(&fuente), "'Circulo' tiene 1 dato y el caso nombra 2");
    }

    #[test]
    fn coincidir_sobre_entero_necesita_comodin() {
        let cuerpo = "    coincidir 1:\n        caso 1:\n            regresa\n";
        assert_eq!(
            error(&en_principal(cuerpo)),
            "este coincidir no cubre todos los valores de Entero"
        );
    }

    #[test]
    fn coincidir_que_regresa_en_todos_los_casos_cuenta_como_regreso() {
        let fuente = format!(
            "{FORMA}función area(f: Forma) -> Decimal:\n    coincidir f:\n        caso Circulo(r):\n            regresa r\n        caso Vacio:\n            regresa 0\nfunción principal():\n    imprimir(area(Forma.Vacio))\n"
        );
        assert!(revisar_fuente(&fuente).is_ok());
    }

    #[test]
    fn error_de_otro_tipo_con_probar() {
        let fuente = "función f() -> Resultado[Entero, Texto]:\n    regresa ok(1)\nfunción g() -> Resultado[Entero, Entero]:\n    x = f()?\n    regresa ok(x)\nfunción principal():\n    imprimir(g())\n";
        assert_eq!(
            error(fuente),
            "el error de este Resultado es Texto y la función regresa errores Entero"
        );
    }

    #[test]
    fn ok_sin_tipo_conocido() {
        assert_eq!(
            error(&en_principal("    r = ok(1)\n")),
            "no sé de qué tipo es el Resultado de este ok(...)"
        );
    }

    #[test]
    fn declaracion_con_tipo_convierte_el_valor() {
        assert!(revisar_fuente(&en_principal("    x: Decimal = 1\n    x = 2.5\n")).is_ok());
        assert_eq!(
            error(&en_principal("    x: Texto = 1\n")),
            "la variable 'x' es Texto y le quieres guardar un Entero"
        );
    }

    #[test]
    fn para_con_dos_variables_sobre_una_lista() {
        assert_eq!(
            error(&en_principal(
                "    para a, b en [1, 2]:\n        imprimir(a)\n"
            )),
            "con dos variables, para recorre un Diccionario"
        );
    }

    #[test]
    fn clave_de_otro_tipo() {
        assert_eq!(
            error(&en_principal("    d = {\"a\": 1}\n    imprimir(d[1])\n")),
            "las claves de este diccionario son Texto y esta es Entero"
        );
    }

    #[test]
    fn la_variable_de_una_comprension_no_sale_de_ella() {
        assert_eq!(
            error(&en_principal(
                "    l = [x para x en rango(3)]\n    imprimir(x)\n"
            )),
            "no existe la variable 'x'"
        );
    }

    #[test]
    fn ordenar_por_algo_que_no_se_compara() {
        assert_eq!(
            error(&en_principal(
                "    l = [[1], [2]]\n    l.ordenar(por = x => x)\n"
            )),
            "no se puede ordenar por un Lista[Entero]; la clave debe ser un número, un Texto o un Booleano"
        );
    }

    #[test]
    fn diccionario_vacio_toma_el_tipo_escrito() {
        assert!(
            revisar_fuente(&en_principal(
                "    d: Diccionario[Texto, Decimal] = {}\n    d[\"a\"] = 1\n"
            ))
            .is_ok()
        );
    }

    #[test]
    fn asignacion_compuesta_sin_variable() {
        assert_eq!(
            error(&en_principal("    total += 1\n")),
            "la variable 'total' no existe todavía"
        );
    }
}
