//! Representación intermedia: el programa después de revisar nombres y tipos.
//!
//! A diferencia del árbol de [`crate::ast`], aquí cada expresión conoce su tipo, las
//! asignaciones ya distinguen entre crear una variable y cambiarla, y las conversiones
//! implícitas (un `Entero` usado donde se espera un `Decimal`) están escritas de forma explícita.

use crate::ast::{OperadorBinario, OperadorUnario};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Tipo {
    Entero,
    Decimal,
    Texto,
    Booleano,
    /// Lo que regresa una función que no regresa nada.
    Nada,
    Lista(Box<Tipo>),
    /// Una `estructura` definida en el programa, por su nombre.
    Estructura(String),
    /// Una `enumeración` definida en el programa, por su nombre.
    Enumeracion(String),
    Opcion(Box<Tipo>),
    Resultado(Box<Tipo>, Box<Tipo>),
    Diccionario(Box<Tipo>, Box<Tipo>),
    /// `Tupla[Entero, Texto]`: valores fijos de distintos tipos, como una tupla de Python.
    Tupla(Vec<Tipo>),
    /// `Función[Entero, Texto]`: los tipos de los parámetros y, al final, el de regreso.
    Funcion(Vec<Tipo>, Box<Tipo>),
}

impl Tipo {
    pub fn nombre(&self) -> String {
        match self {
            Tipo::Entero => "Entero".to_string(),
            Tipo::Decimal => "Decimal".to_string(),
            Tipo::Texto => "Texto".to_string(),
            Tipo::Booleano => "Booleano".to_string(),
            Tipo::Nada => "Nada".to_string(),
            Tipo::Lista(elemento) => format!("Lista[{}]", elemento.nombre()),
            Tipo::Estructura(nombre) | Tipo::Enumeracion(nombre) => nombre.clone(),
            Tipo::Opcion(valor) => format!("Opción[{}]", valor.nombre()),
            Tipo::Resultado(valor, error) => {
                format!("Resultado[{}, {}]", valor.nombre(), error.nombre())
            }
            Tipo::Diccionario(clave, valor) => {
                format!("Diccionario[{}, {}]", clave.nombre(), valor.nombre())
            }
            Tipo::Tupla(elementos) => {
                let nombres: Vec<String> = elementos.iter().map(Tipo::nombre).collect();
                format!("Tupla[{}]", nombres.join(", "))
            }
            Tipo::Funcion(parametros, retorno) => {
                let nombres: Vec<String> = parametros
                    .iter()
                    .chain(std::iter::once(&**retorno))
                    .map(Tipo::nombre)
                    .collect();
                format!("Función[{}]", nombres.join(", "))
            }
        }
    }

    pub fn es_numero(&self) -> bool {
        matches!(self, Tipo::Entero | Tipo::Decimal)
    }

    /// Los valores pequeños se copian; los demás se comparten contando referencias.
    pub fn es_copia(&self) -> bool {
        matches!(
            self,
            Tipo::Entero | Tipo::Decimal | Tipo::Booleano | Tipo::Nada
        )
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Programa {
    /// Los crates de Rust que usa el programa: si hay alguno, se compila con cargo.
    pub crates: Vec<Crate>,
    /// Si el programa usa `es::json`: el generador agrega entonces su apoyo, que nombra la
    /// enumeración `Json`.
    pub usa_json: bool,
    /// Los nombres de los archivos del programa, el principal primero (ver
    /// `error::LINEAS_POR_ARCHIVO`). Vacío si el programa es de un solo archivo.
    pub archivos: Vec<String>,
    pub estructuras: Vec<Estructura>,
    pub enumeraciones: Vec<Enumeracion>,
    pub funciones: Vec<Funcion>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Crate {
    pub nombre: String,
    /// La versión tal como la entiende cargo; `*` si el programa no la dio.
    pub version: String,
    pub posicion: crate::error::Posicion,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Estructura {
    pub nombre: String,
    pub campos: Vec<(String, Tipo)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Enumeracion {
    pub nombre: String,
    /// Cada variante con sus campos (vacíos si no lleva datos).
    pub variantes: Vec<(String, Vec<(String, Tipo)>)>,
}

/// Un caso de `coincidir`, ya revisado.
#[derive(Debug, Clone, PartialEq)]
pub enum Patron {
    Comodin,
    Literal(Expresion),
    /// Una variante de una enumeración, o `algo`/`nada` de una `Opción`, o `ok`/`error` de
    /// un `Resultado`. Cada enlace es la variable (con su tipo) que recibe un dato, o `None`
    /// si el dato se ignora.
    Variante {
        variante: String,
        enlaces: Vec<Option<(String, Tipo)>>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Funcion {
    pub nombre: String,
    pub parametros: Vec<(String, Tipo)>,
    pub retorno: Tipo,
    pub cuerpo: Vec<Sentencia>,
    /// Si el cuerpo usa `?`, que regresa de la función a mitad de una expresión.
    pub usa_probar: bool,
    /// Para cada parámetro, si la función solo lo lee y puede recibirlo prestado (`&T`).
    /// Lo decide [`crate::propiedad::prestar_parametros`].
    pub prestados: Vec<bool>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sentencia {
    /// La línea del archivo `.clb`, para los comentarios del código generado.
    pub linea: usize,
    pub forma: FormaSentencia,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FormaSentencia {
    Expresion(Expresion),
    Declarar {
        nombre: String,
        tipo: Tipo,
        valor: Expresion,
    },
    Asignar {
        nombre: String,
        valor: Expresion,
    },
    /// `lista[indice] = valor`. En `lista[indice] += x`, `valor` usa [`FormaExpresion::Actual`]
    /// para el valor que había, y el objeto y el índice se evalúan una sola vez.
    AsignarIndice {
        objeto: Expresion,
        indice: Expresion,
        valor: Expresion,
    },
    /// `objeto.campo = valor`, con la misma regla para `+=` que `AsignarIndice`.
    AsignarCampo {
        objeto: Expresion,
        campo: String,
        valor: Expresion,
    },
    Si {
        ramas: Vec<(Expresion, Vec<Sentencia>)>,
        sino: Option<Vec<Sentencia>>,
    },
    Mientras {
        condicion: Expresion,
        cuerpo: Vec<Sentencia>,
    },
    /// `para variable en rango(inicio, fin, paso)`, con la misma semántica que en Python.
    Para {
        variable: String,
        inicio: Expresion,
        fin: Expresion,
        paso: Option<Expresion>,
        cuerpo: Vec<Sentencia>,
        /// `para ... en secuencia`: el usuario pidió que no se reparta entre hilos.
        en_secuencia: bool,
    },
    /// `para variable en coleccion`, sobre una `Lista`, las letras de un `Texto` o las
    /// claves de un `Diccionario` (con dos variables, sus claves y valores). Como en Python,
    /// si el cuerpo agrega elementos a una lista, el ciclo también los recorre.
    ParaEn {
        variables: Vec<String>,
        coleccion: Expresion,
        cuerpo: Vec<Sentencia>,
    },
    Regresa(Option<Expresion>),
    Romper,
    Continuar,
    Coincidir {
        valor: Expresion,
        casos: Vec<(Patron, Vec<Sentencia>)>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Expresion {
    pub tipo: Tipo,
    pub forma: FormaExpresion,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FormaExpresion {
    Entero(i64),
    Decimal(f64),
    Texto(Vec<Parte>),
    Booleano(bool),
    Variable(String),
    /// La lectura de un parámetro que la función recibió prestado (`&T`).
    Prestado(String),
    /// La última lectura de una variable: el valor se mueve en lugar de contarse otra vez.
    /// Lo pone el análisis de [`crate::propiedad`].
    Mover(String),
    /// En una asignación compuesta a un elemento o campo, el valor que había antes.
    Actual,
    /// Llamada a una función del programa. `argumentos` va en el orden de los parámetros;
    /// `orden`, si existe, es el orden en que se escribieron (y se deben evaluar).
    Llamada {
        nombre: String,
        argumentos: Vec<Expresion>,
        orden: Option<Vec<usize>>,
        /// Qué argumentos se pasan prestados, en el orden de los parámetros.
        referencias: Vec<bool>,
    },
    /// `[a, b]` o una lista vacía; el tipo de la expresión dice de qué son los elementos.
    Lista(Vec<Expresion>),
    /// Crea una estructura. Los campos van en el orden en que se escribieron.
    Construir {
        estructura: String,
        campos: Vec<(String, Expresion)>,
    },
    Campo {
        objeto: Box<Expresion>,
        campo: String,
    },
    /// `lista[i]` o `texto[i]`, con índices negativos como en Python.
    Indice {
        objeto: Box<Expresion>,
        indice: Box<Expresion>,
    },
    /// `{clave: valor, ...}` o un diccionario vacío.
    Diccionario(Vec<(Expresion, Expresion)>),
    /// `(a, b)`
    Tupla(Vec<Expresion>),
    /// Una función del programa usada como valor: `aplicar(doble, 3)`. `referencias` dice,
    /// como en una llamada, qué parámetros recibe prestados.
    FuncionNombrada {
        nombre: String,
        referencias: Vec<bool>,
    },
    /// `(a, b) => a + b`. Los parámetros y las variables capturadas llevan nombres propios
    /// (`a·f`), así que el cuerpo no se confunde con las variables de afuera. Cada captura
    /// guarda el valor que se copia al crear la función.
    Anonima {
        parametros: Vec<(String, Tipo)>,
        capturas: Vec<(String, Expresion)>,
        cuerpo: Box<Expresion>,
    },
    /// La llamada a una función guardada en un valor: `f(3)`.
    LlamarValor {
        funcion: Box<Expresion>,
        argumentos: Vec<Expresion>,
    },
    /// `tupla[1]`: el índice siempre está escrito en el programa y ya se revisó.
    ElementoTupla {
        tupla: Box<Expresion>,
        indice: usize,
    },
    /// `[elemento para variables en fuente si condicion]`
    Comprension {
        elemento: Box<Expresion>,
        variables: Vec<String>,
        fuente: Box<Fuente>,
        condicion: Option<Box<Expresion>>,
    },
    /// `lista.ordenar(por = x => clave, descendente = d)`
    Ordenar {
        lista: Box<Expresion>,
        clave: Option<(String, Box<Expresion>)>,
        descendente: Box<Expresion>,
    },
    /// Una función de un crate de Rust, declarada bajo su `usar rust::...`. Los argumentos ya
    /// tienen el tipo de la firma.
    Externa {
        modulo: String,
        funcion: String,
        argumentos: Vec<Expresion>,
    },
    /// `sistema.argumentos()`: los argumentos con que se llamó al programa.
    Argumentos,
    /// Una función de la biblioteca estándar, por su nombre interno (`archivo_escribir`,
    /// `leer_linea`): el generador llama a `culebra_<funcion>` y el traductor a `_<funcion>`.
    /// Los argumentos ya tienen el tipo de la firma.
    Biblioteca {
        funcion: String,
        argumentos: Vec<Expresion>,
    },
    /// Una función del módulo `archivo`, por su nombre sin acentos.
    Archivo {
        funcion: String,
        argumentos: Vec<Expresion>,
    },
    /// `nada`, `algo(x)`, `ok(x)` y `error(x)`; el tipo de la expresión dice el resto.
    Nada,
    Algo(Box<Expresion>),
    Ok(Box<Expresion>),
    Error(Box<Expresion>),
    /// Una variante de una enumeración, con sus campos en el orden escrito.
    Variante {
        enumeracion: String,
        variante: String,
        campos: Vec<(String, Expresion)>,
    },
    /// `valor?`
    Probar(Box<Expresion>),
    /// Un método integrado de `Lista`, `Texto`, `Opción` o `Resultado`, por su nombre sin acentos.
    Metodo {
        objeto: Box<Expresion>,
        metodo: String,
        argumentos: Vec<Expresion>,
    },
    Imprimir(Vec<Expresion>),
    /// `texto(x)` o la conversión de una expresión dentro de un texto con llaves.
    ATexto(Box<Expresion>),
    /// `entero(x)` con un `Decimal`: corta los decimales.
    AEntero(Box<Expresion>),
    /// Un `Entero` que se usa como `Decimal`, explícito con `decimal(x)` o implícito.
    ADecimal(Box<Expresion>),
    Longitud(Box<Expresion>),
    Binaria {
        operador: OperadorBinario,
        izquierda: Box<Expresion>,
        derecha: Box<Expresion>,
    },
    Unaria {
        operador: OperadorUnario,
        operando: Box<Expresion>,
    },
}

/// Lo que recorre una comprensión: un rango o una colección. Siempre va en una caja dentro
/// de [`FormaExpresion::Comprension`], así que el tamaño de sus variantes no importa.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum Fuente {
    Rango {
        inicio: Expresion,
        fin: Expresion,
        paso: Option<Expresion>,
    },
    Coleccion(Expresion),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Parte {
    Literal(String),
    Expresion(Expresion),
}
