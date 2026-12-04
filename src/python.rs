//! Traduce un programa ya revisado a Python legible, con la misma salida que el ejecutable
//! que genera Rust.
//!
//! Sirve para dos cosas: como salida de emergencia (un programa de Culebra siempre se puede
//! llevar a Python) y como red de seguridad del compilador: las pruebas diferenciales corren
//! cada programa por los dos caminos y comparan lo que imprimen.
//!
//! Python no tiene límite para los enteros, así que las operaciones con `Entero` pasan por
//! funciones de apoyo que imitan los desbordes de Culebra. Todo lo que el programa usa de
//! apoyo empieza con `_`, y los nombres del usuario que podrían chocar con Python o con el
//! apoyo llevan el prefijo `v_`, igual que en el generador de Rust.

use std::collections::{HashMap, HashSet};
use std::fmt::Write;

use crate::ast::{OperadorBinario, OperadorUnario};
use crate::ir::{
    Enumeracion, Estructura, Expresion, FormaExpresion, FormaSentencia, Fuente, Funcion, Parte,
    Patron, Programa, Sentencia, Tipo,
};

const APOYO: &str = r#"import sys

# Un programa llamado _json.clb se traduce a _json.py, que taparía el módulo json de Python:
# los módulos de la biblioteca se importan sin la carpeta del programa en la ruta.
_carpeta_del_programa = sys.path.pop(0) if sys.path else None
import bisect as _bisect
import json as _json
import math as _math
import os as _os
import random as _random
import time as _time
from dataclasses import dataclass
if _carpeta_del_programa is not None:
    sys.path.insert(0, _carpeta_del_programa)

sys.setrecursionlimit(100000)


class _ErrorCulebra(Exception):
    pass


class _Retorno(Exception):
    """Lo lanza `?` para regresar un error (o `nada`) desde la función que lo usa."""

    def __init__(self, valor):
        self.valor = valor


def _falla(mensaje):
    raise _ErrorCulebra(mensaje)


def _entero(valor, que):
    if valor < -(2**63) or valor > 2**63 - 1:
        _falla(f"{que} dio un resultado que no cabe en un Entero")
    return valor


def _sumar(a, b):
    return _entero(a + b, "una suma")


def _restar(a, b):
    return _entero(a - b, "una resta")


def _multiplicar(a, b):
    return _entero(a * b, "una multiplicación")


def _negar(a):
    return _entero(-a, "cambiar el signo")


def _dividir_entero(a, b):
    if b == 0:
        _falla("división entre cero")
    return _entero(a // b, "una división")


def _residuo(a, b):
    if b == 0:
        _falla("división entre cero")
    return a % b


def _potencia(base, exponente):
    if exponente < 0:
        _falla("un exponente negativo da un Decimal; escribe decimal(base) ** exponente")
    if exponente == 0:
        return 1
    if base in (0, 1):
        return base
    if base == -1:
        return 1 if exponente % 2 == 0 else -1
    if exponente > 64:
        _falla("una potencia dio un resultado que no cabe en un Entero")
    return _entero(base**exponente, "una potencia")


def _potencia_decimal(base, exponente):
    if base == 0 and exponente < 0:
        _falla("división entre cero")
    if base < 0 and exponente == exponente and exponente not in (float("inf"), float("-inf")) and exponente != int(exponente):
        _falla("una potencia con base negativa y exponente con decimales no da un número real")
    try:
        return base**exponente
    except OverflowError:
        _falla("una potencia dio un resultado demasiado grande para un Decimal")


def _dividir(a, b):
    if b == 0:
        _falla("división entre cero")
    return a / b


def _dividir_piso(a, b):
    if b == 0:
        _falla("división entre cero")
    return a // b


def _residuo_decimal(a, b):
    if b == 0:
        _falla("división entre cero")
    return a % b


def _a_entero(x):
    if x != x or x in (float("inf"), float("-inf")) or x >= 2.0**63 or x < -(2.0**63):
        _falla("este Decimal no cabe en un Entero")
    return int(x)


def _rango(inicio, fin, paso=1):
    if paso == 0:
        _falla("el paso de rango no puede ser cero")
    return range(inicio, fin, paso)


def _texto(valor):
    """Como `imprimir` muestra un valor."""
    if valor is True:
        return "verdadero"
    if valor is False:
        return "falso"
    if isinstance(valor, str):
        return valor
    if isinstance(valor, (int, float)):
        return repr(valor)
    return _repr(valor)


def _repr(valor):
    """Como se ve un valor dentro de una lista o una estructura."""
    if isinstance(valor, str):
        return repr(valor)
    if valor is None:
        return "nada"
    if isinstance(valor, list):
        return "[" + ", ".join(_repr(x) for x in valor) + "]"
    if isinstance(valor, tuple):
        coma = "," if len(valor) == 1 else ""
        return "(" + ", ".join(_repr(x) for x in valor) + coma + ")"
    if isinstance(valor, dict):
        return "{" + ", ".join(_repr(k) + ": " + _repr(v) for k, v in valor.items()) + "}"
    if isinstance(valor, _Valor):
        return valor._mostrar()
    return _texto(valor)


def _imprimir(*valores):
    print(" ".join(_texto(valor) for valor in valores))


class _Valor:
    """Base de las estructuras y variantes: se muestran como Nombre(campo=valor)."""

    _nombre = ""
    _campos = ()

    def _mostrar(self):
        if not self._campos and self._sin_parentesis:
            return self._nombre
        partes = ", ".join(f"{visible}={_repr(getattr(self, interno))}" for visible, interno in self._campos)
        return f"{self._nombre}({partes})"

    _sin_parentesis = False


@dataclass
class _Algo(_Valor):
    valor: object

    def _mostrar(self):
        return f"algo({_repr(self.valor)})"


@dataclass
class _Ok(_Valor):
    valor: object

    def _mostrar(self):
        return f"ok({_repr(self.valor)})"


@dataclass
class _Error(_Valor):
    valor: object

    def _mostrar(self):
        return f"error({_repr(self.valor)})"


def _probar(valor):
    if valor is None or isinstance(valor, _Error):
        raise _Retorno(valor)
    return valor.valor


def _posicion(indice, largo, de_que, unidad):
    real = indice + largo if indice < 0 else indice
    if real < 0 or real >= largo:
        plural = "" if largo == 1 else "s"
        _falla(f"el índice {indice} está fuera {de_que}, que tiene {largo} {unidad}{plural}")
    return real


def _indice(lista, indice):
    return lista[_posicion(indice, len(lista), "de la lista", "elemento")]


def _poner(lista, indice, valor):
    lista[_posicion(indice, len(lista), "de la lista", "elemento")] = valor


def _letra(texto, indice):
    return texto[_posicion(indice, len(texto), "del texto", "letra")]


def _sacar(lista):
    if not lista:
        _falla("no se puede sacar un elemento de una lista vacía")
    return lista.pop()


def _sacar_en(lista, indice):
    if not lista:
        _falla("no se puede sacar un elemento de una lista vacía")
    return lista.pop(_posicion(indice, len(lista), "de la lista", "elemento"))


def _posicion_de(lista, valor):
    for posicion, elemento in enumerate(lista):
        if elemento == valor:
            return posicion
    _falla(f"{_repr(valor)} no está en la lista")


def _separar_con(texto, separador):
    if separador == "":
        _falla("el separador no puede ser un texto vacío")
    return texto.split(separador)


def _dicc_leer(diccionario, clave):
    if clave not in diccionario:
        _falla(f"la clave {_repr(clave)} no está en el diccionario")
    return diccionario[clave]


def _dicc_quitar(diccionario, clave):
    if clave not in diccionario:
        _falla(f"la clave {_repr(clave)} no está en el diccionario")
    return diccionario.pop(clave)


def _dicc_obtener(diccionario, clave):
    return _Algo(diccionario[clave]) if clave in diccionario else None


def _recorrer(diccionario):
    try:
        yield from diccionario.items()
    except RuntimeError:
        _falla("el diccionario cambió de tamaño mientras se recorría")


def _valor_opcion(opcion):
    if opcion is None:
        _falla("se pidió el valor de una Opción que es nada")
    return opcion.valor


def _valor_resultado(resultado):
    if isinstance(resultado, _Error):
        _falla(f"se pidió el valor de un Resultado que es error({_repr(resultado.valor)})")
    return resultado.valor


def _opcion_o(opcion, otro):
    return otro if opcion is None else opcion.valor


def _resultado_o(resultado, otro):
    return otro if isinstance(resultado, _Error) else resultado.valor


def _archivo_leer(ruta):
    try:
        with open(ruta, encoding="utf-8", newline="") as archivo:
            return archivo.read()
    except FileNotFoundError:
        motivo = "no existe"
    except PermissionError:
        motivo = "no tengo permiso para leerlo"
    except UnicodeDecodeError:
        motivo = "no es texto UTF-8"
    except OSError as error:
        motivo = str(error)
    _falla(f"no pude leer el archivo '{ruta}': {motivo}")


def _formatear(valor, formato):
    if isinstance(valor, bool) or not isinstance(valor, (int, float)):
        return format(_texto(valor), formato)
    return format(valor, formato)


def _json_leer(texto):
    try:
        crudo = _json.loads(texto)
    except (ValueError, RecursionError):
        return _Error("el texto no es JSON válido")
    return _Ok(_json_a_culebra(crudo))


def _json_a_culebra(valor):
    if valor is None:
        return Json.Nulo()
    if isinstance(valor, bool):
        return Json.Booleano(valor)
    if isinstance(valor, (int, float)):
        try:
            return Json.Numero(float(valor))
        except OverflowError:
            return Json.Numero(float("inf") if valor > 0 else float("-inf"))
    if isinstance(valor, str):
        return Json.Texto(valor)
    if isinstance(valor, list):
        return Json.Lista([_json_a_culebra(v) for v in valor])
    return Json.Objeto({clave: _json_a_culebra(v) for clave, v in valor.items()})


def _json_escribir(valor):
    return _json.dumps(_culebra_a_json(valor), ensure_ascii=False)


def _culebra_a_json(valor):
    if isinstance(valor, Json.Nulo):
        return None
    if isinstance(valor, Json.Lista):
        return [_culebra_a_json(v) for v in valor.valores]
    if isinstance(valor, Json.Objeto):
        return {clave: _culebra_a_json(v) for clave, v in valor.campos.items()}
    return valor.valor


def _afirmar(condicion):
    if not condicion:
        _falla("la afirmación falló")


def _afirmar_con(condicion, mensaje):
    if not condicion:
        _falla(f"la afirmación falló: {mensaje}")


def _maximo(lista):
    if not lista:
        _falla("max de una lista vacía")
    return max(lista)


def _minimo(lista):
    if not lista:
        _falla("min de una lista vacía")
    return min(lista)


def _abs_entero(n):
    return _entero(abs(n), "abs")


def _abs_decimal(x):
    return abs(x)


def _suma_enteros(lista):
    total = 0
    for n in lista:
        total = _sumar(total, n)
    return total


def _suma_decimales(lista):
    total = 0.0
    for x in lista:
        total += x
    return total


def _redondear(x):
    if _math.isnan(x) or _math.isinf(x):
        _falla("este Decimal no cabe en un Entero")
    return _a_entero(float(round(x)))


def _redondear_a(x, digitos):
    if digitos < 0:
        _falla("redondear no acepta un número negativo de dígitos")
    return round(x, digitos)


def _ordenado(lista):
    return sorted(lista)


def _mate_pi():
    return _math.pi


def _mate_e():
    return _math.e


def _mate_raiz(x):
    if x < 0:
        _falla("no existe la raíz de un número negativo")
    return _math.sqrt(x)


def _mate_piso(x):
    if _math.isnan(x) or _math.isinf(x):
        _falla("este Decimal no cabe en un Entero")
    return _a_entero(float(_math.floor(x)))


def _mate_techo(x):
    if _math.isnan(x) or _math.isinf(x):
        _falla("este Decimal no cabe en un Entero")
    return _a_entero(float(_math.ceil(x)))


def _mate_seno(x):
    return _math.sin(x)


def _mate_coseno(x):
    return _math.cos(x)


def _mate_tangente(x):
    return _math.tan(x)


def _mate_exp(x):
    try:
        return _math.exp(x)
    except OverflowError:
        _falla("exp dio un resultado demasiado grande para un Decimal")


def _mate_log(x):
    if x <= 0:
        _falla("el logaritmo solo existe para números positivos")
    return _math.log(x)


def _mate_log10(x):
    if x <= 0:
        _falla("el logaritmo solo existe para números positivos")
    return _math.log10(x)


def _tiempo_ahora():
    return _time.time()


def _tiempo_reloj():
    return _time.perf_counter()


def _tiempo_dormir(segundos):
    if not segundos >= 0:
        _falla("dormir no recibe un tiempo negativo")
    _time.sleep(segundos)


def _azar_semilla(semilla):
    _random.seed(semilla)


def _azar_entero(minimo, maximo):
    if maximo < minimo:
        _falla("azar.entero necesita que el mínimo no pase del máximo")
    return _random.randint(minimo, maximo)


def _azar_decimal():
    return _random.random()


def _azar_elegir(lista):
    if not lista:
        _falla("no se puede elegir de una lista vacía")
    return _random.choice(lista)


def _azar_barajar(lista):
    _random.shuffle(lista)


def _archivo_guardar(ruta, texto, modo):
    try:
        with open(ruta, modo, encoding="utf-8", newline="") as archivo:
            archivo.write(texto)
        return
    except FileNotFoundError:
        motivo = "no existe la carpeta"
    except PermissionError:
        motivo = "no tengo permiso para escribirlo"
    except OSError as error:
        motivo = str(error)
    _falla(f"no pude escribir el archivo '{ruta}': {motivo}")


def _archivo_escribir(ruta, texto):
    _archivo_guardar(ruta, texto, "w")


def _archivo_agregar(ruta, texto):
    _archivo_guardar(ruta, texto, "a")


def _archivo_borrar(ruta):
    try:
        _os.remove(ruta)
        return
    except FileNotFoundError:
        motivo = "no existe"
    except PermissionError:
        motivo = "no tengo permiso para borrarlo"
    except OSError as error:
        motivo = str(error)
    _falla(f"no pude borrar el archivo '{ruta}': {motivo}")


def _archivo_existe(ruta):
    return _os.path.exists(ruta)


def _leer_linea():
    sys.stdout.flush()
    linea = sys.stdin.readline()
    if linea == "":
        return None
    if linea.endswith("\n"):
        linea = linea[:-1]
        if linea.endswith("\r"):
            linea = linea[:-1]
    return linea


def _sistema_salir(codigo):
    sys.stdout.flush()
    sys.exit(max(0, min(255, codigo)))


def _sistema_variable(nombre):
    return _os.environ.get(nombre)


def _archivo_lineas(ruta):
    partes = _archivo_leer(ruta).split("\n")
    if partes and partes[-1] == "":
        partes.pop()
    return [parte[:-1] if parte.endswith("\r") else parte for parte in partes]
"#;

const PRINCIPAL: &str = r#"

def _ubicacion_de(rastro):
    """El archivo y la línea de Culebra del marco más profundo de este archivo que tiene una."""
    archivo = _main.__code__.co_filename
    ubicacion = None
    while rastro is not None:
        if rastro.tb_frame.f_code.co_filename == archivo:
            i = _bisect.bisect_right(_LINEAS_PYTHON, rastro.tb_lineno) - 1
            if i >= 0:
                ubicacion = f"{_ARCHIVOS[_ARCHIVO_DE_LINEA[i]]}:{_LINEAS_CULEBRA[i]}"
        rastro = rastro.tb_next
    return ubicacion


def _main():
    try:
        principal()
    except _ErrorCulebra as error:
        sys.stdout.flush()
        print(f"error al ejecutar el programa: {error}", file=sys.stderr)
        ubicacion = _ubicacion_de(error.__traceback__)
        if ubicacion:
            print(f" --> {ubicacion}", file=sys.stderr)
        sys.exit(101)


if __name__ == "__main__":
    _main()
"#;

pub fn traducir(programa: &Programa, archivo: &str) -> String {
    let mut traductor = Traductor {
        python: String::new(),
        lineas: Vec::new(),
        contador: 0,
        parametros: programa
            .funciones
            .iter()
            .map(|f| {
                let nombres = f.parametros.iter().map(|(n, _)| n.clone()).collect();
                (f.nombre.clone(), nombres)
            })
            .collect(),
        variantes: programa
            .enumeraciones
            .iter()
            .flat_map(|e| {
                e.variantes.iter().map(|(variante, campos)| {
                    let nombres = campos.iter().map(|(c, _)| c.clone()).collect();
                    ((e.nombre.clone(), variante.clone()), nombres)
                })
            })
            .collect(),
        variables: variables_del_programa(programa),
    };
    let _ = writeln!(
        traductor.python,
        "# Generado por Culebra {} a partir de {archivo}. No lo edites a mano.",
        env!("CARGO_PKG_VERSION")
    );
    traductor.python.push_str(APOYO);
    for estructura in &programa.estructuras {
        traductor.estructura(estructura);
    }
    for enumeracion in &programa.enumeraciones {
        traductor.enumeracion(enumeracion);
    }
    for funcion in &programa.funciones {
        traductor.funcion(funcion);
    }
    // De la posición de cada sentencia en el texto, su línea en Python; la tabla va al final
    // para no mover ninguna de las líneas que describe.
    let mut python_lineas = Vec::new();
    let mut culebra_lineas = Vec::new();
    let mut archivos: Vec<String> = Vec::new();
    let mut archivo_de_linea = Vec::new();
    let mut linea = 1;
    let mut recorrido = 0;
    for (posicion, linea_culebra) in &traductor.lineas {
        linea += traductor.python[recorrido..*posicion].matches('\n').count();
        recorrido = *posicion;
        python_lineas.push(linea.to_string());
        let (archivo, local) =
            crate::generador::ubicar(*linea_culebra, &programa.archivos, archivo);
        let indice = match archivos.iter().position(|a| a == archivo) {
            Some(indice) => indice,
            None => {
                archivos.push(archivo.to_string());
                archivos.len() - 1
            }
        };
        culebra_lineas.push(local.to_string());
        archivo_de_linea.push(indice.to_string());
    }
    let _ = write!(
        traductor.python,
        "\n\n_ARCHIVOS = [{}]\n_LINEAS_PYTHON = [{}]\n_LINEAS_CULEBRA = [{}]\n_ARCHIVO_DE_LINEA = [{}]\n",
        archivos
            .iter()
            .map(|a| texto_python(a))
            .collect::<Vec<_>>()
            .join(", "),
        python_lineas.join(", "),
        culebra_lineas.join(", "),
        archivo_de_linea.join(", ")
    );
    traductor.python.push_str(PRINCIPAL);
    traductor.python
}

struct Traductor {
    python: String,
    /// Dónde empieza cada sentencia en `python` y su línea en Culebra, para que un error al
    /// ejecutar diga la línea del programa original.
    lineas: Vec<(usize, usize)>,
    /// Para dar nombres únicos a las variables auxiliares de `coincidir`.
    contador: usize,
    /// Los nombres de los parámetros de cada función, para las llamadas con nombre.
    parametros: HashMap<String, Vec<String>>,
    /// Los campos de cada variante, para leer los datos que nombra un caso.
    variantes: HashMap<(String, String), Vec<String>>,
    /// Los nombres de variables del programa. En Culebra una función, un tipo y una variable
    /// pueden llamarse igual; en Python no, así que la función o el tipo cambian de nombre.
    variables: HashSet<String>,
}

impl Traductor {
    fn linea(&mut self, nivel: usize, texto: &str) {
        let _ = writeln!(self.python, "{}{texto}", "    ".repeat(nivel));
    }

    /// Una clase de datos con lo que necesita para mostrarse como en Culebra.
    fn clase(&mut self, nivel: usize, nombre: &str, visible: &str, campos: &[(String, Tipo)]) {
        self.linea(nivel, "@dataclass");
        self.linea(nivel, &format!("class {nombre}(_Valor):"));
        let dentro = nivel + 1;
        self.linea(dentro, &format!("_nombre = {}", texto_python(visible)));
        let lista: Vec<String> = campos
            .iter()
            .map(|(campo, _)| {
                format!(
                    "({}, {})",
                    texto_python(campo),
                    texto_python(&variable(campo))
                )
            })
            .collect();
        let coma = if lista.len() == 1 { "," } else { "" };
        self.linea(dentro, &format!("_campos = ({}{coma})", lista.join(", ")));
        for (campo, _) in campos {
            self.linea(dentro, &format!("{}: object", variable(campo)));
        }
    }

    fn estructura(&mut self, estructura: &Estructura) {
        self.python.push_str("\n\n");
        self.clase(
            0,
            &self.global(&estructura.nombre),
            &estructura.nombre,
            &estructura.campos,
        );
    }

    /// Una enumeración es una clase que agrupa una clase por variante, así que se escribe
    /// igual que en Culebra: `Forma.Circulo(radio=2.0)`.
    fn enumeracion(&mut self, enumeracion: &Enumeracion) {
        self.python.push_str("\n\n");
        let nombre = self.global(&enumeracion.nombre);
        self.linea(0, &format!("class {nombre}:"));
        for (indice, (variante, campos)) in enumeracion.variantes.iter().enumerate() {
            if indice > 0 {
                self.python.push('\n');
            }
            let visible = format!("{}.{variante}", enumeracion.nombre);
            self.clase(1, &variable(variante), &visible, campos);
            if campos.is_empty() {
                self.linea(2, "_sin_parentesis = True");
            }
        }
    }

    fn funcion(&mut self, funcion: &Funcion) {
        let parametros: Vec<String> = funcion
            .parametros
            .iter()
            .map(|(nombre, _)| variable(nombre))
            .collect();
        self.python.push_str("\n\n");
        self.linea(
            0,
            &format!(
                "def {}({}):",
                self.global(&funcion.nombre),
                parametros.join(", ")
            ),
        );
        if funcion.usa_probar {
            self.linea(1, "try:");
            self.bloque(&funcion.cuerpo, 2);
            self.linea(1, "except _Retorno as retorno:");
            self.linea(2, "return retorno.valor");
        } else {
            self.bloque(&funcion.cuerpo, 1);
        }
    }

    fn bloque(&mut self, sentencias: &[Sentencia], nivel: usize) {
        for sentencia in sentencias {
            self.sentencia(sentencia, nivel);
        }
    }

    fn sentencia(&mut self, sentencia: &Sentencia, nivel: usize) {
        self.lineas.push((self.python.len(), sentencia.linea));
        match &sentencia.forma {
            FormaSentencia::Expresion(expresion) => {
                let texto = self.expresion(expresion);
                self.linea(nivel, &texto);
            }
            FormaSentencia::Declarar { nombre, valor, .. }
            | FormaSentencia::Asignar { nombre, valor } => {
                let texto = format!("{} = {}", variable(nombre), self.expresion(valor));
                self.linea(nivel, &texto);
            }
            FormaSentencia::AsignarIndice {
                objeto,
                indice,
                valor,
            } => {
                let es_diccionario = matches!(objeto.tipo, Tipo::Diccionario(..));
                let (objeto, indice, valor_py) = (
                    self.expresion(objeto),
                    self.expresion(indice),
                    self.expresion(valor),
                );
                if usa_actual(valor) {
                    self.linea(nivel, &format!("_objeto = {objeto}"));
                    self.linea(nivel, &format!("_i = {indice}"));
                    let leer = if es_diccionario {
                        "_dicc_leer(_objeto, _i)"
                    } else {
                        "_indice(_objeto, _i)"
                    };
                    self.linea(nivel, &format!("_actual = {leer}"));
                    let guardar = if es_diccionario {
                        format!("_objeto[_i] = {valor_py}")
                    } else {
                        format!("_poner(_objeto, _i, {valor_py})")
                    };
                    self.linea(nivel, &guardar);
                } else if es_diccionario {
                    // Python evalúa `d[k] = v` empezando por `v`, igual que Culebra.
                    self.linea(nivel, &format!("{objeto}[{indice}] = {valor_py}"));
                } else {
                    self.linea(nivel, &format!("_valor = {valor_py}"));
                    self.linea(nivel, &format!("_poner({objeto}, {indice}, _valor)"));
                }
            }
            FormaSentencia::AsignarCampo {
                objeto,
                campo,
                valor,
            } => {
                let campo = variable(campo);
                let objeto_py = self.expresion(objeto);
                let valor_py = self.expresion(valor);
                if usa_actual(valor) {
                    self.linea(nivel, &format!("_objeto = {objeto_py}"));
                    self.linea(nivel, &format!("_actual = _objeto.{campo}"));
                    self.linea(nivel, &format!("_objeto.{campo} = {valor_py}"));
                } else {
                    self.linea(nivel, &format!("{objeto_py}.{campo} = {valor_py}"));
                }
            }
            FormaSentencia::Si { ramas, sino } => {
                for (indice, (condicion, cuerpo)) in ramas.iter().enumerate() {
                    let entrada = if indice == 0 { "if" } else { "elif" };
                    let texto = format!("{entrada} {}:", self.expresion(condicion));
                    self.linea(nivel, &texto);
                    self.bloque(cuerpo, nivel + 1);
                }
                if let Some(cuerpo) = sino {
                    self.linea(nivel, "else:");
                    self.bloque(cuerpo, nivel + 1);
                }
            }
            FormaSentencia::Mientras { condicion, cuerpo } => {
                let texto = format!("while {}:", self.expresion(condicion));
                self.linea(nivel, &texto);
                self.bloque(cuerpo, nivel + 1);
            }
            FormaSentencia::Para {
                variable: nombre,
                inicio,
                fin,
                paso,
                cuerpo,
                ..
            } => {
                let rango = match paso {
                    None => format!("range({}, {})", self.expresion(inicio), self.expresion(fin)),
                    Some(paso) => format!(
                        "_rango({}, {}, {})",
                        self.expresion(inicio),
                        self.expresion(fin),
                        self.expresion(paso)
                    ),
                };
                self.linea(nivel, &format!("for {} in {rango}:", variable(nombre)));
                self.bloque(cuerpo, nivel + 1);
            }
            FormaSentencia::ParaEn {
                variables,
                coleccion,
                cuerpo,
            } => {
                let encabezado = self.recorrido(variables, coleccion);
                self.linea(nivel, &format!("for {encabezado}:"));
                self.bloque(cuerpo, nivel + 1);
            }
            FormaSentencia::Coincidir { valor, casos } => self.coincidir(valor, casos, nivel),
            FormaSentencia::Regresa(Some(valor)) => {
                let texto = format!("return {}", self.expresion(valor));
                self.linea(nivel, &texto);
            }
            FormaSentencia::Regresa(None) => self.linea(nivel, "return"),
            FormaSentencia::Romper => self.linea(nivel, "break"),
            FormaSentencia::Continuar => self.linea(nivel, "continue"),
        }
    }

    /// `variables in coleccion`, para un `for` o una comprensión.
    fn recorrido(&mut self, variables: &[String], coleccion: &Expresion) -> String {
        let nombres: Vec<String> = variables.iter().map(|v| variable(v)).collect();
        let valor = self.expresion(coleccion);
        match (&coleccion.tipo, nombres.as_slice()) {
            (Tipo::Diccionario(..), [clave]) => format!("{clave}, _ in _recorrer({valor})"),
            (Tipo::Diccionario(..), _) => format!("{} in _recorrer({valor})", nombres.join(", ")),
            _ => format!("{} in {valor}", nombres.join(", ")),
        }
    }

    fn coincidir(&mut self, valor: &Expresion, casos: &[(Patron, Vec<Sentencia>)], nivel: usize) {
        self.contador += 1;
        let valor_v = format!("_valor_{}", self.contador);
        let texto = format!("{valor_v} = {}", self.expresion(valor));
        self.linea(nivel, &texto);
        for (indice, (patron, cuerpo)) in casos.iter().enumerate() {
            let ultimo = indice + 1 == casos.len();
            let condicion = match patron {
                Patron::Comodin => None,
                // Un Booleano con sus dos casos cubre todo: el último va en `else`.
                Patron::Literal(_) if ultimo && valor.tipo == Tipo::Booleano => None,
                Patron::Literal(literal) => {
                    Some(format!("{valor_v} == {}", self.expresion(literal)))
                }
                Patron::Variante { variante, .. } => {
                    Some(self.condicion_de_variante(&valor.tipo, variante, &valor_v))
                }
            };
            let entrada = match (&condicion, indice) {
                (None, 0) => "if True:".to_string(),
                (None, _) => "else:".to_string(),
                (Some(condicion), 0) => format!("if {condicion}:"),
                (Some(condicion), _) => format!("elif {condicion}:"),
            };
            self.linea(nivel, &entrada);
            if let Patron::Variante { variante, enlaces } = patron {
                let campos = match &valor.tipo {
                    Tipo::Enumeracion(nombre) => self.variantes
                        [&(nombre.clone(), variante.clone())]
                        .iter()
                        .map(|campo| variable(campo))
                        .collect(),
                    _ => vec!["valor".to_string(); enlaces.len()],
                };
                for (enlace, campo) in enlaces.iter().zip(campos) {
                    if let Some((nombre, _)) = enlace {
                        self.linea(
                            nivel + 1,
                            &format!("{} = {valor_v}.{campo}", variable(nombre)),
                        );
                    }
                }
            }
            self.bloque(cuerpo, nivel + 1);
        }
    }

    fn expresion(&mut self, expresion: &Expresion) -> String {
        match &expresion.forma {
            FormaExpresion::Entero(valor) => valor.to_string(),
            FormaExpresion::Decimal(valor) => decimal_python(*valor),
            FormaExpresion::Booleano(true) => "True".to_string(),
            FormaExpresion::Booleano(false) => "False".to_string(),
            FormaExpresion::Texto(partes) => self.texto(partes),
            FormaExpresion::Variable(nombre)
            | FormaExpresion::Mover(nombre)
            | FormaExpresion::Prestado(nombre) => variable(nombre),
            FormaExpresion::Actual => "_actual".to_string(),
            FormaExpresion::Tupla(elementos) => {
                let partes: Vec<String> = elementos.iter().map(|e| self.expresion(e)).collect();
                match partes.as_slice() {
                    [uno] => format!("({uno},)"),
                    _ => format!("({})", partes.join(", ")),
                }
            }
            FormaExpresion::ElementoTupla { tupla, indice } => {
                format!("{}[{indice}]", self.expresion(tupla))
            }
            FormaExpresion::FuncionNombrada { nombre, .. } => self.global(nombre),
            FormaExpresion::Anonima {
                parametros,
                capturas,
                cuerpo,
            } => {
                let nombres: Vec<String> = parametros.iter().map(|(n, _)| variable(n)).collect();
                let funcion = format!(
                    "(lambda {}: {})",
                    nombres.join(", "),
                    self.expresion(cuerpo)
                );
                if capturas.is_empty() {
                    funcion
                } else {
                    // Las capturas se copian al crear la función, como en Rust.
                    let locales: Vec<String> = capturas.iter().map(|(n, _)| variable(n)).collect();
                    let valores: Vec<String> =
                        capturas.iter().map(|(_, v)| self.expresion(v)).collect();
                    format!(
                        "(lambda {}: {funcion})({})",
                        locales.join(", "),
                        valores.join(", ")
                    )
                }
            }
            FormaExpresion::LlamarValor {
                funcion,
                argumentos,
            } => {
                let valores: Vec<String> = argumentos.iter().map(|a| self.expresion(a)).collect();
                format!("{}({})", self.expresion(funcion), valores.join(", "))
            }
            FormaExpresion::Llamada {
                nombre,
                argumentos,
                orden,
                ..
            } => {
                let valores: Vec<String> = argumentos.iter().map(|a| self.expresion(a)).collect();
                let lista = match orden {
                    None => valores.join(", "),
                    // Con nombre, Python evalúa los argumentos en el orden escrito.
                    Some(orden) => {
                        let nombres = self.parametros[nombre].clone();
                        orden
                            .iter()
                            .map(|&p| format!("{}={}", variable(&nombres[p]), valores[p]))
                            .collect::<Vec<_>>()
                            .join(", ")
                    }
                };
                format!("{}({lista})", self.global(nombre))
            }
            FormaExpresion::Imprimir(argumentos) => {
                let valores: Vec<String> = argumentos.iter().map(|a| self.expresion(a)).collect();
                format!("_imprimir({})", valores.join(", "))
            }
            FormaExpresion::ATexto(valor) => format!("_texto({})", self.expresion(valor)),
            FormaExpresion::AEntero(valor) => format!("_a_entero({})", self.expresion(valor)),
            FormaExpresion::ADecimal(valor) => format!("float({})", self.expresion(valor)),
            FormaExpresion::Longitud(valor) => format!("len({})", self.expresion(valor)),
            FormaExpresion::Lista(elementos) => {
                let elementos: Vec<String> = elementos.iter().map(|e| self.expresion(e)).collect();
                format!("[{}]", elementos.join(", "))
            }
            FormaExpresion::Diccionario(pares) => {
                let pares: Vec<String> = pares
                    .iter()
                    .map(|(c, v)| format!("{}: {}", self.expresion(c), self.expresion(v)))
                    .collect();
                format!("{{{}}}", pares.join(", "))
            }
            FormaExpresion::Construir { estructura, campos } => {
                let campos: Vec<String> = campos
                    .iter()
                    .map(|(campo, valor)| format!("{}={}", variable(campo), self.expresion(valor)))
                    .collect();
                format!("{}({})", self.global(estructura), campos.join(", "))
            }
            FormaExpresion::Variante {
                enumeracion,
                variante,
                campos,
            } => {
                let campos: Vec<String> = campos
                    .iter()
                    .map(|(campo, valor)| format!("{}={}", variable(campo), self.expresion(valor)))
                    .collect();
                format!(
                    "{}.{}({})",
                    self.global(enumeracion),
                    variable(variante),
                    campos.join(", ")
                )
            }
            FormaExpresion::Campo { objeto, campo } => {
                format!("{}.{}", self.expresion(objeto), variable(campo))
            }
            FormaExpresion::Indice { objeto, indice } => {
                let funcion = match objeto.tipo {
                    Tipo::Texto => "_letra",
                    Tipo::Diccionario(..) => "_dicc_leer",
                    _ => "_indice",
                };
                format!(
                    "{funcion}({}, {})",
                    self.expresion(objeto),
                    self.expresion(indice)
                )
            }
            FormaExpresion::Metodo {
                objeto,
                metodo,
                argumentos,
            } => self.metodo(objeto, metodo, argumentos),
            FormaExpresion::Comprension {
                elemento,
                variables,
                fuente,
                condicion,
            } => {
                let recorrido = match &**fuente {
                    Fuente::Coleccion(coleccion) => self.recorrido(variables, coleccion),
                    Fuente::Rango { inicio, fin, paso } => {
                        let rango = match paso {
                            None => format!(
                                "range({}, {})",
                                self.expresion(inicio),
                                self.expresion(fin)
                            ),
                            Some(paso) => format!(
                                "_rango({}, {}, {})",
                                self.expresion(inicio),
                                self.expresion(fin),
                                self.expresion(paso)
                            ),
                        };
                        format!("{} in {rango}", variable(&variables[0]))
                    }
                };
                let condicion = match condicion {
                    Some(condicion) => format!(" if {}", self.expresion(condicion)),
                    None => String::new(),
                };
                format!("[{} for {recorrido}{condicion}]", self.expresion(elemento))
            }
            FormaExpresion::Ordenar {
                lista,
                clave,
                descendente,
            } => {
                let clave = match clave {
                    Some((parametro, cuerpo)) => format!(
                        "key=lambda {}: {}, ",
                        variable(parametro),
                        self.expresion(cuerpo)
                    ),
                    None => String::new(),
                };
                format!(
                    "{}.sort({clave}reverse={})",
                    self.expresion(lista),
                    self.expresion(descendente)
                )
            }
            FormaExpresion::Archivo {
                funcion,
                argumentos,
            } => format!("_archivo_{funcion}({})", self.expresion(&argumentos[0])),
            FormaExpresion::Externa { .. } => {
                unreachable!("traducir_a_python rechaza antes los programas con crates")
            }
            FormaExpresion::Nada => "None".to_string(),
            FormaExpresion::Argumentos => "sys.argv[1:]".to_string(),
            FormaExpresion::Biblioteca {
                funcion,
                argumentos,
            } => {
                let argumentos: Vec<String> =
                    argumentos.iter().map(|a| self.expresion(a)).collect();
                format!("_{funcion}({})", argumentos.join(", "))
            }
            FormaExpresion::Algo(valor) => format!("_Algo({})", self.expresion(valor)),
            FormaExpresion::Ok(valor) => format!("_Ok({})", self.expresion(valor)),
            FormaExpresion::Error(valor) => format!("_Error({})", self.expresion(valor)),
            FormaExpresion::Probar(valor) => format!("_probar({})", self.expresion(valor)),
            FormaExpresion::Unaria { operador, operando } => {
                let operando_py = self.expresion(operando);
                match (operador, &operando.tipo) {
                    (OperadorUnario::Negativo, Tipo::Entero) => format!("_negar({operando_py})"),
                    (OperadorUnario::Negativo, _) => format!("(-{operando_py})"),
                    (OperadorUnario::No, _) => format!("(not {operando_py})"),
                }
            }
            FormaExpresion::Binaria {
                operador,
                izquierda,
                derecha,
            } => self.binaria(*operador, izquierda, derecha),
        }
    }

    fn binaria(
        &mut self,
        operador: OperadorBinario,
        izquierda: &Expresion,
        derecha: &Expresion,
    ) -> String {
        use OperadorBinario as O;
        let a = self.expresion(izquierda);
        let b = self.expresion(derecha);
        let entero = izquierda.tipo == Tipo::Entero;
        match operador {
            O::Suma if entero => format!("_sumar({a}, {b})"),
            O::Resta if entero => format!("_restar({a}, {b})"),
            O::Multiplicacion if entero => format!("_multiplicar({a}, {b})"),
            O::DivisionEntera if entero => format!("_dividir_entero({a}, {b})"),
            O::Residuo if entero => format!("_residuo({a}, {b})"),
            O::Potencia if entero => format!("_potencia({a}, {b})"),
            O::Potencia => format!("_potencia_decimal({a}, {b})"),
            O::Division => format!("_dividir({a}, {b})"),
            O::DivisionEntera => format!("_dividir_piso({a}, {b})"),
            O::Residuo => format!("_residuo_decimal({a}, {b})"),
            O::Y => format!("({a} and {b})"),
            O::O => format!("({a} or {b})"),
            O::En => format!("({a} in {b})"),
            O::NoEn => format!("({a} not in {b})"),
            otro => format!("({a} {} {b})", otro.simbolo()),
        }
    }

    fn metodo(&mut self, objeto: &Expresion, metodo: &str, argumentos: &[Expresion]) -> String {
        let o = self.expresion(objeto);
        let args: Vec<String> = argumentos.iter().map(|a| self.expresion(a)).collect();
        let lista = args.join(", ");
        match (&objeto.tipo, metodo, args.as_slice()) {
            (Tipo::Lista(_), "agregar", _) => format!("{o}.append({lista})"),
            (Tipo::Lista(_), "sacar", []) => format!("_sacar({o})"),
            (Tipo::Lista(_), "sacar", _) => format!("_sacar_en({o}, {lista})"),
            (Tipo::Lista(_), "insertar", _) => format!("{o}.insert({lista})"),
            (Tipo::Lista(_), "ordenar", _) => format!("{o}.sort()"),
            (Tipo::Lista(_), "invertir", _) => format!("{o}.reverse()"),
            (Tipo::Lista(_) | Tipo::Diccionario(..), "limpiar", _) => format!("{o}.clear()"),
            (Tipo::Lista(_) | Tipo::Diccionario(..), "copiar", _) => format!("{o}.copy()"),
            (Tipo::Lista(_), "posicion", _) => format!("_posicion_de({o}, {lista})"),
            (Tipo::Lista(_) | Tipo::Texto, "contar", _) => format!("{o}.count({lista})"),
            (Tipo::Lista(_), "tomar", [n]) => format!("{o}[:{n}]"),
            (Tipo::Texto, "minusculas", _) => format!("{o}.lower()"),
            (Tipo::Texto, "mayusculas", _) => format!("{o}.upper()"),
            (Tipo::Texto, "recortar", _) => format!("{o}.strip()"),
            (Tipo::Texto, "separar", []) => format!("{o}.split()"),
            (Tipo::Texto, "separar", _) => format!("_separar_con({o}, {lista})"),
            (Tipo::Texto, "reemplazar", _) => format!("{o}.replace({lista})"),
            (Tipo::Texto, "empieza_con", _) => format!("{o}.startswith({lista})"),
            (Tipo::Texto, "termina_con", _) => format!("{o}.endswith({lista})"),
            (Tipo::Texto, "buscar", _) => format!("{o}.find({lista})"),
            (Tipo::Texto, "unir", _) => format!("{o}.join({lista})"),
            (Tipo::Diccionario(..), "obtener", [_]) => format!("_dicc_obtener({o}, {lista})"),
            (Tipo::Diccionario(..), "obtener", _) => format!("{o}.get({lista})"),
            (Tipo::Diccionario(..), "claves", _) => format!("list({o}.keys())"),
            (Tipo::Diccionario(..), "valores", _) => format!("list({o}.values())"),
            (Tipo::Diccionario(..), "quitar", _) => format!("_dicc_quitar({o}, {lista})"),
            (Tipo::Opcion(_), "es_algo", _) => format!("({o} is not None)"),
            (Tipo::Opcion(_), "es_nada", _) => format!("({o} is None)"),
            (Tipo::Opcion(_), "valor", _) => format!("_valor_opcion({o})"),
            (Tipo::Opcion(_), _, _) => format!("_opcion_o({o}, {lista})"),
            (Tipo::Resultado(..), "es_ok", _) => format!("isinstance({o}, _Ok)"),
            (Tipo::Resultado(..), "es_error", _) => format!("isinstance({o}, _Error)"),
            (Tipo::Resultado(..), "valor", _) => format!("_valor_resultado({o})"),
            (Tipo::Resultado(..), _, _) => format!("_resultado_o({o}, {lista})"),
            (tipo, metodo, _) => unreachable!("método {metodo} sin traducción para {tipo:?}"),
        }
    }

    fn texto(&mut self, partes: &[Parte]) -> String {
        let piezas: Vec<String> = partes
            .iter()
            .map(|parte| match parte {
                Parte::Literal(texto) => texto_python(texto),
                Parte::Expresion(valor) => format!("_texto({})", self.expresion(valor)),
            })
            .collect();
        match piezas.as_slice() {
            [] => "\"\"".to_string(),
            [una] if matches!(partes[0], Parte::Literal(_)) => una.clone(),
            _ => format!("({})", piezas.join(" + ")),
        }
    }
}

fn usa_actual(expresion: &Expresion) -> bool {
    match &expresion.forma {
        FormaExpresion::Actual => true,
        FormaExpresion::Binaria {
            izquierda, derecha, ..
        } => usa_actual(izquierda) || usa_actual(derecha),
        FormaExpresion::ADecimal(valor) => usa_actual(valor),
        _ => false,
    }
}

const PALABRAS_DE_PYTHON: &[&str] = &[
    "False",
    "None",
    "True",
    "and",
    "as",
    "assert",
    "async",
    "await",
    "break",
    "class",
    "continue",
    "def",
    "del",
    "elif",
    "else",
    "except",
    "finally",
    "for",
    "from",
    "global",
    "if",
    "import",
    "in",
    "is",
    "lambda",
    "nonlocal",
    "not",
    "or",
    "pass",
    "raise",
    "return",
    "try",
    "while",
    "with",
    "yield",
    "match",
    "case",
    "type",
    "abs",
    "all",
    "any",
    "bool",
    "dict",
    "enumerate",
    "float",
    "getattr",
    "int",
    "isinstance",
    "len",
    "list",
    "max",
    "min",
    "object",
    "open",
    "print",
    "range",
    "repr",
    "str",
    "super",
    "sys",
    "dataclass",
];

/// El nombre en Python de una variable, campo o tipo de Culebra.
fn variable(nombre: &str) -> String {
    if PALABRAS_DE_PYTHON.contains(&nombre) || nombre.starts_with('_') || nombre.starts_with("v_") {
        format!("v_{nombre}")
    } else {
        nombre.to_string()
    }
}

/// Las variables de todas las funciones: parámetros, declaradas, de ciclos, de casos y de
/// comprensiones.
fn variables_del_programa(programa: &Programa) -> HashSet<String> {
    fn en_expresion(expresion: &Expresion, nombres: &mut HashSet<String>) {
        match &expresion.forma {
            FormaExpresion::Comprension {
                elemento,
                variables,
                fuente,
                condicion,
            } => {
                nombres.extend(variables.iter().cloned());
                en_expresion(elemento, nombres);
                if let Some(condicion) = condicion {
                    en_expresion(condicion, nombres);
                }
                match &**fuente {
                    Fuente::Coleccion(coleccion) => en_expresion(coleccion, nombres),
                    Fuente::Rango { inicio, fin, paso } => {
                        en_expresion(inicio, nombres);
                        en_expresion(fin, nombres);
                        if let Some(paso) = paso {
                            en_expresion(paso, nombres);
                        }
                    }
                }
            }
            FormaExpresion::Ordenar {
                lista,
                clave,
                descendente,
            } => {
                en_expresion(lista, nombres);
                en_expresion(descendente, nombres);
                if let Some((parametro, cuerpo)) = clave {
                    nombres.insert(parametro.clone());
                    en_expresion(cuerpo, nombres);
                }
            }
            _ => {
                for hijo in crate::propiedad::hijos_ref(expresion) {
                    en_expresion(hijo, nombres);
                }
            }
        }
    }
    fn en_bloque(sentencias: &[Sentencia], nombres: &mut HashSet<String>) {
        for sentencia in sentencias {
            let mut expresiones: Vec<&Expresion> = Vec::new();
            match &sentencia.forma {
                FormaSentencia::Declarar { nombre, valor, .. }
                | FormaSentencia::Asignar { nombre, valor } => {
                    nombres.insert(nombre.clone());
                    expresiones.push(valor);
                }
                FormaSentencia::Expresion(valor) | FormaSentencia::Regresa(Some(valor)) => {
                    expresiones.push(valor);
                }
                FormaSentencia::AsignarIndice {
                    objeto,
                    indice,
                    valor,
                } => expresiones.extend([objeto, indice, valor]),
                FormaSentencia::AsignarCampo { objeto, valor, .. } => {
                    expresiones.extend([objeto, valor]);
                }
                FormaSentencia::Si { ramas, sino } => {
                    for (condicion, cuerpo) in ramas {
                        expresiones.push(condicion);
                        en_bloque(cuerpo, nombres);
                    }
                    if let Some(cuerpo) = sino {
                        en_bloque(cuerpo, nombres);
                    }
                }
                FormaSentencia::Mientras { condicion, cuerpo } => {
                    expresiones.push(condicion);
                    en_bloque(cuerpo, nombres);
                }
                FormaSentencia::Para {
                    variable,
                    inicio,
                    fin,
                    paso,
                    cuerpo,
                    ..
                } => {
                    nombres.insert(variable.clone());
                    expresiones.extend([inicio, fin]);
                    expresiones.extend(paso.iter());
                    en_bloque(cuerpo, nombres);
                }
                FormaSentencia::ParaEn {
                    variables,
                    coleccion,
                    cuerpo,
                } => {
                    nombres.extend(variables.iter().cloned());
                    expresiones.push(coleccion);
                    en_bloque(cuerpo, nombres);
                }
                FormaSentencia::Coincidir { valor, casos } => {
                    expresiones.push(valor);
                    for (patron, cuerpo) in casos {
                        if let Patron::Variante { enlaces, .. } = patron {
                            nombres.extend(enlaces.iter().flatten().map(|(n, _)| n.clone()));
                        }
                        en_bloque(cuerpo, nombres);
                    }
                }
                FormaSentencia::Regresa(None)
                | FormaSentencia::Romper
                | FormaSentencia::Continuar => {}
            }
            for expresion in expresiones {
                en_expresion(expresion, nombres);
            }
        }
    }
    let mut nombres = HashSet::new();
    for funcion in &programa.funciones {
        nombres.extend(funcion.parametros.iter().map(|(n, _)| n.clone()));
        en_bloque(&funcion.cuerpo, &mut nombres);
    }
    nombres
}

impl Traductor {
    fn condicion_de_variante(&self, tipo: &Tipo, variante: &str, valor: &str) -> String {
        match (tipo, variante) {
            (Tipo::Opcion(_), "algo") => format!("{valor} is not None"),
            (Tipo::Opcion(_), _) => format!("{valor} is None"),
            (Tipo::Resultado(..), "ok") => format!("isinstance({valor}, _Ok)"),
            (Tipo::Resultado(..), _) => format!("isinstance({valor}, _Error)"),
            (Tipo::Enumeracion(nombre), variante) => format!(
                "isinstance({valor}, {}.{})",
                self.global(nombre),
                variable(variante)
            ),
            _ => "False".to_string(),
        }
    }

    /// El nombre en Python de una función, estructura o enumeración. Si una variable se
    /// llama igual, lleva un prefijo para que la variable no la tape.
    fn global(&self, nombre: &str) -> String {
        if nombre == "principal" {
            "principal".to_string()
        } else if self.variables.contains(nombre) {
            format!("g_{nombre}")
        } else {
            variable(nombre)
        }
    }
}

fn decimal_python(valor: f64) -> String {
    if valor.is_infinite() {
        return if valor > 0.0 {
            "float(\"inf\")".to_string()
        } else {
            "float(\"-inf\")".to_string()
        };
    }
    format!("{valor:?}")
}

/// Un texto como literal de Python entre comillas dobles.
fn texto_python(texto: &str) -> String {
    let mut resultado = String::from("\"");
    for c in texto.chars() {
        match c {
            '\\' => resultado.push_str("\\\\"),
            '"' => resultado.push_str("\\\""),
            '\n' => resultado.push_str("\\n"),
            '\r' => resultado.push_str("\\r"),
            '\t' => resultado.push_str("\\t"),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                let _ = write!(resultado, "\\x{:02x}", c as u32);
            }
            c => resultado.push(c),
        }
    }
    resultado.push('"');
    resultado
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::{lexico, semantico, sintactico};

    fn python(fuente: &str) -> String {
        let programa = sintactico::analizar(&lexico::analizar(fuente).unwrap()).unwrap();
        traducir(&semantico::revisar(&programa).unwrap(), "prueba.clb")
    }

    #[test]
    fn los_nombres_que_chocan_con_python_llevan_prefijo() {
        assert_eq!(variable("lambda"), "v_lambda");
        assert_eq!(variable("len"), "v_len");
        assert_eq!(variable("_privado"), "v__privado");
        assert_eq!(variable("v_x"), "v_v_x");
        assert_eq!(variable("año"), "año");
    }

    #[test]
    fn textos_con_caracteres_especiales() {
        assert_eq!(texto_python("dijo \"sí\"\n\\"), r#""dijo \"sí\"\n\\""#);
        assert_eq!(texto_python("\u{1}"), r#""\x01""#);
    }

    #[test]
    fn la_aritmetica_de_enteros_revisa_desbordes() {
        let generado = python("función principal():\n    a = 7\n    imprimir(a * 2 + 1, a / 2)\n");
        assert!(
            generado
                .contains("_imprimir(_sumar(_multiplicar(a, 2), 1), _dividir(float(a), float(2)))")
        );
    }

    #[test]
    fn una_funcion_con_probar_atrapa_el_retorno() {
        let generado = python(
            "función f() -> Resultado[Entero, Texto]:\n    regresa ok(1)\nfunción g() -> Resultado[Entero, Texto]:\n    x = f()?\n    regresa ok(x)\nfunción principal():\n    imprimir(g())\n",
        );
        assert!(generado.contains("def g():\n    try:\n        x = _probar(f())"));
        assert!(generado.contains("    except _Retorno as retorno:\n        return retorno.valor"));
        assert!(!generado.contains("def f():\n    try:"));
    }

    #[test]
    fn los_argumentos_con_nombre_conservan_el_orden_escrito() {
        let generado = python(
            "función resta(a: Entero, b: Entero) -> Entero:\n    regresa a - b\nfunción principal():\n    imprimir(resta(b = 1, a = 2))\n",
        );
        assert!(generado.contains("resta(b=1, a=2)"));
    }
}
