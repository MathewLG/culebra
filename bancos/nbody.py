# n-body, la misma versión en Python para comparar.

class Cuerpo:
    def __init__(self, px, py, pz, vx, vy, vz, masa):
        self.px, self.py, self.pz = px, py, pz
        self.vx, self.vy, self.vz = vx, vy, vz
        self.masa = masa

def sistema():
    pi = 3.141592653589793
    masa_solar = 4 * pi * pi
    dias = 365.24
    return [
        Cuerpo(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, masa_solar),
        Cuerpo(4.84143144246472090e+00, -1.16032004402742839e+00, -1.03622044471123109e-01,
               1.66007664274403694e-03 * dias, 7.69901118419740425e-03 * dias,
               -6.90460016972063023e-05 * dias, 9.54791938424326609e-04 * masa_solar),
        Cuerpo(8.34336671824457987e+00, 4.12479856412430479e+00, -4.03523417114321381e-01,
               -2.76742510726862411e-03 * dias, 4.99852801234917238e-03 * dias,
               2.30417297573763929e-05 * dias, 2.85885980666130812e-04 * masa_solar),
        Cuerpo(1.28943695621391310e+01, -1.51111514016986312e+01, -2.23307578892655734e-01,
               2.96460137564761618e-03 * dias, 2.37847173959480950e-03 * dias,
               -2.96589568540237556e-05 * dias, 4.36624404335156298e-05 * masa_solar),
        Cuerpo(1.53796971148509165e+01, -2.59193146099879641e+01, 1.79258772950371181e-01,
               2.68067772490389322e-03 * dias, 1.62824170038242295e-03 * dias,
               -9.51592254519715870e-05 * dias, 5.15138902046611451e-05 * masa_solar),
    ]

def ajustar_momento(cuerpos):
    px = py = pz = 0.0
    for c in cuerpos:
        px += c.vx * c.masa
        py += c.vy * c.masa
        pz += c.vz * c.masa
    sol = cuerpos[0]
    sol.vx = -px / sol.masa
    sol.vy = -py / sol.masa
    sol.vz = -pz / sol.masa

def energia(cuerpos):
    e = 0.0
    n = len(cuerpos)
    for i in range(n):
        a = cuerpos[i]
        e += 0.5 * a.masa * (a.vx * a.vx + a.vy * a.vy + a.vz * a.vz)
        for j in range(i + 1, n):
            b = cuerpos[j]
            dx = a.px - b.px
            dy = a.py - b.py
            dz = a.pz - b.pz
            e -= a.masa * b.masa / (dx * dx + dy * dy + dz * dz) ** 0.5
    return e

def avanzar(cuerpos, dt):
    n = len(cuerpos)
    for i in range(n):
        a = cuerpos[i]
        for j in range(i + 1, n):
            b = cuerpos[j]
            dx = a.px - b.px
            dy = a.py - b.py
            dz = a.pz - b.pz
            d2 = dx * dx + dy * dy + dz * dz
            magnitud = dt / (d2 * d2 ** 0.5)
            a.vx -= dx * b.masa * magnitud
            a.vy -= dy * b.masa * magnitud
            a.vz -= dz * b.masa * magnitud
            b.vx += dx * a.masa * magnitud
            b.vy += dy * a.masa * magnitud
            b.vz += dz * a.masa * magnitud
    for c in cuerpos:
        c.px += dt * c.vx
        c.py += dt * c.vy
        c.pz += dt * c.vz

cuerpos = sistema()
ajustar_momento(cuerpos)
print(energia(cuerpos))
for i in range(200000):
    avanzar(cuerpos, 0.01)
print(energia(cuerpos))
