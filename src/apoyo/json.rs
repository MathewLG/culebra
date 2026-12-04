
// ---- es::json, con las mismas reglas que el módulo json de Python ----

fn culebra_json_leer(texto: &str) -> Result<Rc<Enum_Json>, Rc<str>> {
    let letras: Vec<char> = texto.chars().collect();
    let mut lector = CulebraJson { letras, i: 0, profundidad: 0 };
    lector.espacios();
    let valor = lector.valor();
    lector.espacios();
    match valor {
        Some(valor) if lector.i == lector.letras.len() => Ok(valor),
        _ => Err(Rc::from("el texto no es JSON válido")),
    }
}

struct CulebraJson {
    letras: Vec<char>,
    i: usize,
    profundidad: usize,
}

impl CulebraJson {
    fn espacios(&mut self) {
        while self.i < self.letras.len() && matches!(self.letras[self.i], ' ' | '\t' | '\n' | '\r') {
            self.i += 1;
        }
    }

    fn sigue(&self, palabra: &str) -> bool {
        palabra.chars().enumerate().all(|(k, c)| self.letras.get(self.i + k) == Some(&c))
    }

    fn valor(&mut self) -> Option<Rc<Enum_Json>> {
        let c = *self.letras.get(self.i)?;
        let palabras: [(&str, fn() -> Enum_Json); 6] = [
            ("null", || Enum_Json::Nulo),
            ("true", || Enum_Json::Booleano { valor: true }),
            ("false", || Enum_Json::Booleano { valor: false }),
            ("NaN", || Enum_Json::Numero { valor: f64::NAN }),
            ("Infinity", || Enum_Json::Numero { valor: f64::INFINITY }),
            ("-Infinity", || Enum_Json::Numero { valor: f64::NEG_INFINITY }),
        ];
        for (palabra, crear) in palabras {
            if self.sigue(palabra) {
                self.i += palabra.chars().count();
                return Some(Rc::new(crear()));
            }
        }
        match c {
            '"' => self.texto().map(|valor| Rc::new(Enum_Json::Texto { valor: Rc::from(valor) })),
            '[' | '{' => {
                self.profundidad += 1;
                if self.profundidad > 10_000 {
                    return None;
                }
                let valor = if c == '[' { self.lista() } else { self.objeto() };
                self.profundidad -= 1;
                valor
            }
            '-' | '0'..='9' => self.numero(),
            _ => None,
        }
    }

    fn digitos(&mut self) -> bool {
        let desde = self.i;
        while self.letras.get(self.i).is_some_and(char::is_ascii_digit) {
            self.i += 1;
        }
        self.i > desde
    }

    fn numero(&mut self) -> Option<Rc<Enum_Json>> {
        let inicio = self.i;
        if self.letras.get(self.i) == Some(&'-') {
            self.i += 1;
        }
        if self.letras.get(self.i) == Some(&'0') {
            self.i += 1;
        } else if !self.digitos() {
            return None;
        }
        if self.letras.get(self.i) == Some(&'.') {
            let antes = self.i;
            self.i += 1;
            if !self.digitos() {
                self.i = antes;
            }
        }
        if self.letras.get(self.i).is_some_and(|c| matches!(c, 'e' | 'E')) {
            let antes = self.i;
            self.i += 1;
            if self.letras.get(self.i).is_some_and(|c| matches!(c, '+' | '-')) {
                self.i += 1;
            }
            if !self.digitos() {
                self.i = antes;
            }
        }
        let texto: String = self.letras[inicio..self.i].iter().collect();
        let valor: f64 = texto.parse().ok()?;
        // Python lee un número sin punto ni exponente como entero: -0 es 0.
        let entero = !texto.contains(['.', 'e', 'E']);
        let valor = if entero && valor == 0.0 { 0.0 } else { valor };
        Some(Rc::new(Enum_Json::Numero { valor }))
    }

    fn texto(&mut self) -> Option<String> {
        self.i += 1;
        let mut texto = String::new();
        loop {
            let c = *self.letras.get(self.i)?;
            self.i += 1;
            match c {
                '"' => return Some(texto),
                '\\' => {
                    let escape = *self.letras.get(self.i)?;
                    self.i += 1;
                    match escape {
                        '"' => texto.push('"'),
                        '\\' => texto.push('\\'),
                        '/' => texto.push('/'),
                        'b' => texto.push('\u{8}'),
                        'f' => texto.push('\u{c}'),
                        'n' => texto.push('\n'),
                        'r' => texto.push('\r'),
                        't' => texto.push('\t'),
                        'u' => {
                            let alto = self.hex4()?;
                            let codigo = if (0xD800..0xDC00).contains(&alto) && self.sigue("\\u") {
                                let antes = self.i;
                                self.i += 2;
                                match self.hex4() {
                                    Some(bajo) if (0xDC00..0xE000).contains(&bajo) => {
                                        0x10000 + ((alto - 0xD800) << 10) + (bajo - 0xDC00)
                                    }
                                    _ => {
                                        self.i = antes;
                                        alto
                                    }
                                }
                            } else {
                                alto
                            };
                            texto.push(char::from_u32(codigo).unwrap_or('\u{FFFD}'));
                        }
                        _ => return None,
                    }
                }
                c if (c as u32) < 0x20 => return None,
                c => texto.push(c),
            }
        }
    }

    fn hex4(&mut self) -> Option<u32> {
        let texto: String = self.letras.get(self.i..self.i + 4)?.iter().collect();
        if !texto.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        self.i += 4;
        u32::from_str_radix(&texto, 16).ok()
    }

    fn lista(&mut self) -> Option<Rc<Enum_Json>> {
        self.i += 1;
        let mut valores = Vec::new();
        self.espacios();
        if self.letras.get(self.i) == Some(&']') {
            self.i += 1;
            return Some(Rc::new(Enum_Json::Lista { valores: culebra_lista(valores) }));
        }
        loop {
            self.espacios();
            valores.push(self.valor()?);
            self.espacios();
            match self.letras.get(self.i)? {
                ',' => self.i += 1,
                ']' => {
                    self.i += 1;
                    return Some(Rc::new(Enum_Json::Lista { valores: culebra_lista(valores) }));
                }
                _ => return None,
            }
        }
    }

    fn objeto(&mut self) -> Option<Rc<Enum_Json>> {
        self.i += 1;
        let mut pares = Vec::new();
        self.espacios();
        if self.letras.get(self.i) == Some(&'}') {
            self.i += 1;
            return Some(Rc::new(Enum_Json::Objeto { campos: culebra_diccionario(pares) }));
        }
        loop {
            self.espacios();
            if self.letras.get(self.i) != Some(&'"') {
                return None;
            }
            let clave: Rc<str> = Rc::from(self.texto()?);
            self.espacios();
            if self.letras.get(self.i) != Some(&':') {
                return None;
            }
            self.i += 1;
            self.espacios();
            pares.push((clave, self.valor()?));
            self.espacios();
            match self.letras.get(self.i)? {
                ',' => self.i += 1,
                '}' => {
                    self.i += 1;
                    return Some(Rc::new(Enum_Json::Objeto { campos: culebra_diccionario(pares) }));
                }
                _ => return None,
            }
        }
    }
}

fn culebra_json_escribir(valor: &Rc<Enum_Json>) -> Rc<str> {
    let mut texto = String::new();
    culebra_json_escribir_en(valor, &mut texto);
    Rc::from(texto)
}

fn culebra_json_texto(valor: &str, salida: &mut String) {
    salida.push('"');
    for c in valor.chars() {
        match c {
            '"' => salida.push_str("\\\""),
            '\\' => salida.push_str("\\\\"),
            '\n' => salida.push_str("\\n"),
            '\r' => salida.push_str("\\r"),
            '\t' => salida.push_str("\\t"),
            '\u{8}' => salida.push_str("\\b"),
            '\u{c}' => salida.push_str("\\f"),
            c if (c as u32) < 0x20 => salida.push_str(&format!("\\u{:04x}", c as u32)),
            c => salida.push(c),
        }
    }
    salida.push('"');
}

fn culebra_json_escribir_en(valor: &Rc<Enum_Json>, salida: &mut String) {
    match &**valor {
        Enum_Json::Nulo => salida.push_str("null"),
        Enum_Json::Booleano { valor } => salida.push_str(if *valor { "true" } else { "false" }),
        Enum_Json::Numero { valor } => {
            if valor.is_nan() {
                salida.push_str("NaN");
            } else if valor.is_infinite() {
                salida.push_str(if *valor > 0.0 { "Infinity" } else { "-Infinity" });
            } else {
                salida.push_str(&culebra_decimal_a_texto(*valor));
            }
        }
        Enum_Json::Texto { valor } => culebra_json_texto(valor, salida),
        Enum_Json::Lista { valores } => {
            salida.push('[');
            for (k, elemento) in valores.borrow().iter().enumerate() {
                if k > 0 {
                    salida.push_str(", ");
                }
                culebra_json_escribir_en(elemento, salida);
            }
            salida.push(']');
        }
        Enum_Json::Objeto { campos } => {
            salida.push('{');
            for (k, (clave, elemento)) in campos.borrow().pares.iter().enumerate() {
                if k > 0 {
                    salida.push_str(", ");
                }
                culebra_json_texto(clave, salida);
                salida.push_str(": ");
                culebra_json_escribir_en(elemento, salida);
            }
            salida.push('}');
        }
    }
}
