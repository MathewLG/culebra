//! Revisión de nombres y tipos. Convierte el árbol del programa en la representación
//! intermedia de [`crate::ir`], o explica en español por qué el programa no tiene sentido.
//!
//! Si esta etapa aprueba un programa y rustc lo rechaza, es un error de Culebra, no del usuario.

use std::collections::{HashMap, HashSet};

use crate::ast::{self, OperadorBinario, OperadorUnario};
use crate::error::{Error, Posicion};
use crate::ir::{self, FormaExpresion, FormaSentencia, Parte, Tipo};

/// Nombres que Culebra ya usa para sus funciones integradas.
const INTEGRADAS: [&str; 6] = [
    "imprimir", "texto", "entero", "decimal", "longitud", "rango",
];

/// Nombres de tipos que no se pueden usar para una estructura.
const TIPOS_INTEGRADOS: [&str; 10] = [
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
];

type Campos = Vec<(String, Tipo)>;

pub fn revisar(programa: &ast::Programa) -> Result<ir::Programa, Error> {
    let estructuras = revisar_estructuras(programa)?;

    let mut firmas: HashMap<String, Firma> = HashMap::new();
    for funcion in &programa.funciones {
        if INTEGRADAS.contains(&funcion.nombre.as_str()) {
            return Err(Error::nuevo(
                format!("'{}' ya es una función de Culebra", funcion.nombre),
                funcion.posicion,
            )
            .con_ayuda("elige otro nombre para tu función"));
        }
        if estructuras.contains_key(&funcion.nombre) {
            return Err(Error::nuevo(
                format!("ya existe una estructura llamada '{}'", funcion.nombre),
                funcion.posicion,
            )
            .con_ayuda("una función y una estructura no pueden llamarse igual"));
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
                tipo_escrito(&parametro.tipo, &estructuras)?,
            ));
        }
        let retorno = match &funcion.retorno {
            Some(tipo) => tipo_escrito(tipo, &estructuras)?,
            None => Tipo::Nada,
        };
        let firma = Firma {
            parametros,
            retorno,
            posicion: funcion.posicion,
        };
        if let Some(anterior) = firmas.insert(funcion.nombre.clone(), firma) {
            return Err(Error::nuevo(
                format!("la función '{}' ya existe", funcion.nombre),
                funcion.posicion,
            )
            .con_ayuda(format!(
                "la primera definición está en la línea {}",
                anterior.posicion.linea
            )));
        }
    }

    match firmas.get("principal") {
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

    let mut funciones = Vec::new();
    for funcion in &programa.funciones {
        let firma = &firmas[&funcion.nombre];
        let mut revisor = Revisor {
            firmas: &firmas,
            estructuras: &estructuras,
            retorno: firma.retorno.clone(),
            ambitos: vec![firma.parametros.iter().cloned().collect()],
            cerradas: HashMap::new(),
            ciclos: 0,
        };
        let cuerpo = revisor.bloque_sin_ambito(&funcion.cuerpo)?;
        if firma.retorno != Tipo::Nada && !siempre_regresa(&cuerpo) {
            return Err(Error::nuevo(
                format!(
                    "la función '{}' no regresa un {} en todos los caminos",
                    funcion.nombre,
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
        });
    }

    let estructuras = programa
        .estructuras
        .iter()
        .map(|estructura| ir::Estructura {
            nombre: estructura.nombre.clone(),
            campos: estructuras[&estructura.nombre].clone(),
        })
        .collect();
    Ok(ir::Programa {
        estructuras,
        funciones,
    })
}

/// Revisa las estructuras en dos pasos: primero los nombres, para que un campo pueda usar
/// una estructura definida más abajo, y después los campos.
fn revisar_estructuras(programa: &ast::Programa) -> Result<HashMap<String, Campos>, Error> {
    let mut estructuras: HashMap<String, Campos> = HashMap::new();
    let mut posiciones: HashMap<&str, Posicion> = HashMap::new();
    for estructura in &programa.estructuras {
        let nombre = estructura.nombre.as_str();
        if TIPOS_INTEGRADOS.contains(&nombre) || INTEGRADAS.contains(&nombre) {
            return Err(Error::nuevo(
                format!("'{nombre}' ya es un nombre de Culebra"),
                estructura.posicion,
            )
            .con_ayuda("elige otro nombre para tu estructura"));
        }
        if let Some(anterior) = posiciones.insert(nombre, estructura.posicion) {
            return Err(Error::nuevo(
                format!("la estructura '{nombre}' ya existe"),
                estructura.posicion,
            )
            .con_ayuda(format!(
                "la primera definición está en la línea {}",
                anterior.linea
            )));
        }
        estructuras.insert(nombre.to_string(), Vec::new());
    }
    for estructura in &programa.estructuras {
        let mut campos = Vec::new();
        let mut vistos = HashSet::new();
        for campo in &estructura.campos {
            if !vistos.insert(campo.nombre.as_str()) {
                return Err(Error::nuevo(
                    format!("el campo '{}' está repetido", campo.nombre),
                    campo.posicion,
                ));
            }
            campos.push((
                campo.nombre.clone(),
                tipo_escrito(&campo.tipo, &estructuras)?,
            ));
        }
        estructuras.insert(estructura.nombre.clone(), campos);
    }
    Ok(estructuras)
}

struct Firma {
    parametros: Vec<(String, Tipo)>,
    retorno: Tipo,
    posicion: Posicion,
}

struct Revisor<'a> {
    firmas: &'a HashMap<String, Firma>,
    estructuras: &'a HashMap<String, Campos>,
    retorno: Tipo,
    /// Variables visibles, del ámbito más externo (los parámetros) al más interno.
    ambitos: Vec<HashMap<String, Tipo>>,
    /// Variables que existieron en un bloque que ya se cerró, para explicar mejor el error
    /// cuando alguien las usa fuera de él.
    cerradas: HashMap<String, Tipo>,
    ciclos: usize,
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
        sentencias.iter().map(|s| self.sentencia(s)).collect()
    }

    /// Un bloque de ciclo con su variable ya declarada.
    fn bloque_de_ciclo(
        &mut self,
        variable: &str,
        tipo: Tipo,
        cuerpo: &[ast::Sentencia],
    ) -> Result<Vec<ir::Sentencia>, Error> {
        self.ambitos
            .push(HashMap::from([(variable.to_string(), tipo)]));
        self.ciclos += 1;
        let cuerpo = self.bloque_sin_ambito(cuerpo);
        self.ciclos -= 1;
        if let Some(ambito) = self.ambitos.pop() {
            self.cerradas.extend(ambito);
        }
        cuerpo
    }

    fn sentencia(&mut self, sentencia: &ast::Sentencia) -> Result<ir::Sentencia, Error> {
        let linea = sentencia.posicion().linea;
        let forma = match sentencia {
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
                operador,
                valor,
                posicion,
            } => match destino {
                ast::Destino::Variable(nombre) => {
                    self.asignacion(nombre, *operador, valor, *posicion)?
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
                variable,
                iterable,
                cuerpo,
                ..
            } => self.para(variable, iterable, cuerpo)?,
            ast::Sentencia::Regresa { valor, posicion } => {
                self.regresa(valor.as_ref(), *posicion)?
            }
            ast::Sentencia::Romper(posicion) | ast::Sentencia::Continuar(posicion) => {
                let es_romper = matches!(sentencia, ast::Sentencia::Romper(_));
                if self.ciclos == 0 {
                    let palabra = if es_romper { "romper" } else { "continuar" };
                    return Err(Error::nuevo(
                        format!("{palabra} solo se puede usar dentro de un mientras o un para"),
                        *posicion,
                    ));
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
        operador: Option<OperadorBinario>,
        valor: &ast::Expresion,
        posicion: Posicion,
    ) -> Result<FormaSentencia, Error> {
        let actual = self.buscar(nombre);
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
                    .con_ayuda("una variable conserva el tipo con el que se creó; usa otra variable o convierte el valor")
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
        variable: &str,
        iterable: &ast::Expresion,
        cuerpo: &[ast::Sentencia],
    ) -> Result<FormaSentencia, Error> {
        if let ast::Expresion::Llamada {
            nombre,
            argumentos,
            posicion,
        } = iterable
            && nombre == "rango"
        {
            return self.para_rango(variable, argumentos, *posicion, cuerpo);
        }
        let coleccion = self.valor(iterable)?;
        let tipo = match &coleccion.tipo {
            Tipo::Lista(elemento) => (**elemento).clone(),
            Tipo::Texto => Tipo::Texto,
            otro => {
                return Err(Error::nuevo(
                    format!(
                        "para recorre un rango, una Lista o un Texto, y esto es {}",
                        otro.nombre()
                    ),
                    iterable.posicion(),
                )
                .con_ayuda("por ejemplo: para i en rango(10): o para x en lista:"));
            }
        };
        let cuerpo = self.bloque_de_ciclo(variable, tipo, cuerpo)?;
        Ok(FormaSentencia::ParaEn {
            variable: variable.to_string(),
            coleccion,
            cuerpo,
        })
    }

    fn para_rango(
        &mut self,
        variable: &str,
        argumentos: &[ast::Argumento],
        posicion: Posicion,
        cuerpo: &[ast::Sentencia],
    ) -> Result<FormaSentencia, Error> {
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
        let fin = fin.unwrap_or_else(cero);
        let cuerpo = self.bloque_de_ciclo(variable, Tipo::Entero, cuerpo)?;
        Ok(FormaSentencia::Para {
            variable: variable.to_string(),
            inicio,
            fin,
            paso,
            cuerpo,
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
                            self.valor(dentro).map(Parte::Expresion)
                        }
                    })
                    .collect::<Result<_, Error>>()?;
                (Tipo::Texto, FormaExpresion::Texto(partes))
            }
            ast::Expresion::Variable { nombre, posicion } => match self.buscar(nombre) {
                Some(tipo) => (tipo, FormaExpresion::Variable(nombre.clone())),
                None => return Err(self.variable_desconocida(nombre, *posicion)),
            },
            ast::Expresion::Llamada {
                nombre,
                argumentos,
                posicion,
            } => {
                return self.llamada(nombre, argumentos, *posicion);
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
                let tipo = match &objeto_ir.tipo {
                    Tipo::Lista(elemento) => (**elemento).clone(),
                    Tipo::Texto => Tipo::Texto,
                    otro => {
                        return Err(Error::nuevo(
                            format!("un {} no tiene elementos para leer con [ ]", otro.nombre()),
                            objeto.posicion(),
                        ));
                    }
                };
                let indice = self.indice(indice)?;
                (
                    tipo,
                    FormaExpresion::Indice {
                        objeto: Box::new(objeto_ir),
                        indice: Box::new(indice),
                    },
                )
            }
            ast::Expresion::Lista {
                elementos,
                posicion,
            } => return self.lista(elementos, *posicion, esperado),
            ast::Expresion::Construir {
                tipo,
                argumentos,
                posicion,
            } => {
                let tipo = tipo_escrito(tipo, self.estructuras)?;
                if !argumentos.is_empty() {
                    return Err(Error::nuevo(
                        format!("{}() se crea vacía, sin argumentos", tipo.nombre()),
                        *posicion,
                    )
                    .con_ayuda("para crearla con elementos escribe una lista: [1, 2, 3]"));
                }
                (tipo, FormaExpresion::Lista(Vec::new()))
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
        let campos = &self.estructuras[nombre];
        match campos.iter().find(|(c, _)| c == campo) {
            Some((_, tipo)) => Ok(tipo.clone()),
            None => {
                let nombres: Vec<&str> = campos.iter().map(|(c, _)| c.as_str()).collect();
                Err(
                    Error::nuevo(format!("{nombre} no tiene el campo '{campo}'"), posicion)
                        .con_ayuda(format!("sus campos son: {}", nombres.join(", "))),
                )
            }
        }
    }

    fn llamada(
        &mut self,
        nombre: &str,
        argumentos: &[ast::Argumento],
        posicion: Posicion,
    ) -> Result<ir::Expresion, Error> {
        if !INTEGRADAS.contains(&nombre) {
            if let Some(campos) = self.estructuras.get(nombre) {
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
            let Some(firma) = self.firmas.get(nombre) else {
                return Err(Error::nuevo(
                    format!("no existe la función '{nombre}'"),
                    posicion,
                ));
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
            "imprimir" => (Tipo::Nada, FormaExpresion::Imprimir(valores)),
            "texto" => (
                Tipo::Texto,
                FormaExpresion::ATexto(Box::new(un_argumento(valores)?)),
            ),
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
                if !matches!(valor.tipo, Tipo::Texto | Tipo::Lista(_)) {
                    return Err(Error::nuevo(
                        format!(
                            "longitud recibe un Texto o una Lista y le diste un {}",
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
                        ));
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
                    ));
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
        let objeto = self.valor(objeto)?;
        let canonico = sin_acentos(nombre);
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
                        if !matches!(
                            elemento,
                            Tipo::Entero | Tipo::Decimal | Tipo::Texto | Tipo::Booleano
                        ) {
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
            Error::nuevo(format!("no existe la variable '{nombre}'"), posicion)
        }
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
        Tipo::Nada | Tipo::Estructura(_) => return None,
    })
}

fn metodo_desconocido(tipo: &Tipo, nombre: &str, posicion: Posicion) -> Error {
    let disponibles = match tipo {
        Tipo::Lista(_) => {
            "agregar, sacar, insertar, ordenar, invertir, limpiar, copiar, posicion, contar"
        }
        Tipo::Texto => {
            "minúsculas, mayúsculas, recortar, separar, reemplazar, empieza_con, termina_con, buscar, contar, unir"
        }
        _ => {
            return Error::nuevo(format!("un {} no tiene métodos", tipo.nombre()), posicion);
        }
    };
    Error::nuevo(
        format!("{} no tiene el método '{nombre}'", tipo.nombre()),
        posicion,
    )
    .con_ayuda(format!("los métodos disponibles son: {disponibles}"))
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

fn tipo_escrito(
    tipo: &ast::TipoEscrito,
    estructuras: &HashMap<String, Campos>,
) -> Result<Tipo, Error> {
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
    match tipo.nombre.as_str() {
        "Entero" => sin_argumentos(Tipo::Entero),
        "Decimal" => sin_argumentos(Tipo::Decimal),
        "Texto" => sin_argumentos(Tipo::Texto),
        "Booleano" => sin_argumentos(Tipo::Booleano),
        "Lista" => match tipo.argumentos.as_slice() {
            [elemento] => Ok(Tipo::Lista(Box::new(tipo_escrito(elemento, estructuras)?))),
            _ => Err(Error::nuevo(
                "una Lista lleva exactamente un tipo entre corchetes",
                tipo.posicion,
            )
            .con_ayuda("por ejemplo: Lista[Entero]")),
        },
        "Diccionario" | "Opción" | "Opcion" | "Resultado" => Err(Error::nuevo(
            format!("el tipo {} todavía no existe en Culebra", tipo.nombre),
            tipo.posicion,
        )),
        nombre if estructuras.contains_key(nombre) => {
            sin_argumentos(Tipo::Estructura(nombre.to_string()))
        }
        otro => Err(
            Error::nuevo(format!("no conozco el tipo '{otro}'"), tipo.posicion)
                .con_ayuda("los tipos disponibles son Entero, Decimal, Texto, Booleano, Lista[...] y las estructuras de tu programa"),
        ),
    }
}

/// Convierte un valor al tipo esperado cuando la conversión es segura (de `Entero` a
/// `Decimal`). Si los tipos no son compatibles, devuelve el valor sin cambios como error.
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
        O::En | O::NoEn => match &b {
            Tipo::Lista(elemento) => match convertir(izquierda, elemento) {
                Ok(izquierda) => Some(construir(Tipo::Booleano, izquierda, derecha)),
                Err(_) => None,
            },
            Tipo::Texto if a == Tipo::Texto => Some(construir(Tipo::Booleano, izquierda, derecha)),
            _ => None,
        },
        O::Suma if a == Tipo::Texto && b == Tipo::Texto => {
            Some(construir(Tipo::Texto, izquierda, derecha))
        }
        O::Suma | O::Resta | O::Multiplicacion | O::DivisionEntera | O::Residuo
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
        O::Igual | O::Distinto
            if a == b && matches!(a, Tipo::Booleano | Tipo::Lista(_) | Tipo::Estructura(_)) =>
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
            error = error.con_ayuda("en busca un elemento en una Lista o un texto dentro de otro Texto");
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

    #[test]
    fn asignacion_compuesta_sin_variable() {
        assert_eq!(
            error(&en_principal("    total += 1\n")),
            "la variable 'total' no existe todavía"
        );
    }
}
