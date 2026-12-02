import math, struct, zlib, os

W = H = 256
OUT = os.path.dirname(os.path.abspath(__file__))

def lerp(a, b, t): return a + (b - a) * t

# 背景：深色圆角方块 + 蓝紫渐变 + 一个 "N" 折线
BG1 = (14, 16, 22)      # 近黑
BG2 = (28, 30, 44)
ACC_A = (86, 134, 254)  # deepseek blue
ACC_B = (168, 92, 255)  # violet

def rounded_alpha(x, y, w, h, r):
    # 圆角矩形内部=1, 边缘抗锯齿
    cx = min(max(x, r), w - r)
    cy = min(max(y, r), h - r)
    d = math.hypot(x - cx, y - cy) - r
    return max(0.0, min(1.0, -d + 0.5))

def n_path(t):
    """返回 'N' 笔画折线：(0,1)->(0,0)->(1,1)->(1,0) 参数化"""
    pts = [(0.26, 0.74), (0.26, 0.26), (0.74, 0.74), (0.74, 0.26)]
    segs = []
    total = 0.0
    for i in range(len(pts) - 1):
        a, b = pts[i], pts[i + 1]
        L = math.hypot(b[0] - a[0], b[1] - a[1])
        segs.append((a, b, L))
        total += L
    d = t * total
    for a, b, L in segs:
        if d <= L:
            u = d / L
            return lerp(a[0], b[0], u), lerp(a[1], b[1], u)
        d -= L
    return pts[-1]

def dist_to_n(x, y):
    best = 1e9
    steps = 220
    for i in range(steps + 1):
        px, py = n_path(i / steps)
        best = min(best, math.hypot(x - px, y - py))
    return best

px = bytearray()
for y in range(H):
    px.append(0)  # PNG filter byte
    for x in range(W):
        nx, ny = (x + 0.5) / W, (y + 0.5) / H
        # 对角渐变
        g = (nx * 0.55 + ny * 0.45)
        r = lerp(BG1[0], BG2[0], g)
        gg = lerp(BG1[1], BG2[1], g)
        b = lerp(BG1[2], BG2[2], g)

        # 渐变描边光晕（左上偏蓝，右下偏紫）
        d = dist_to_n(nx, ny)
        stroke_r = 0.052
        glow = max(0.0, 1.0 - max(0.0, d - stroke_r) / 0.10)
        mixed = lerp(0, 1, nx)
        ar = lerp(ACC_A[0], ACC_B[0], mixed)
        ag = lerp(ACC_A[1], ACC_B[1], mixed)
        ab = lerp(ACC_A[2], ACC_B[2], mixed)
        r = lerp(r, ar, glow * 0.45)
        gg = lerp(gg, ag, glow * 0.45)
        b = lerp(b, ab, glow * 0.45)

        # 笔画实体（抗锯齿）
        core = max(0.0, min(1.0, (stroke_r - d) / (1.5 / W) + 0.5)) if d < stroke_r else 0.0
        r = lerp(r, ar, core)
        gg = lerp(gg, ag, core)
        b = lerp(b, ab, core)

        # 顶部高光
        hi = max(0.0, 1.0 - ny * 5.0)
        r = lerp(r, 255, hi * 0.06)
        gg = lerp(gg, 255, hi * 0.06)
        b = lerp(b, 255, hi * 0.06)

        a = rounded_alpha(x + 0.5, y + 0.5, W, H, 56.0) * 255
        px += bytes((int(max(0, min(255, r))), int(max(0, min(255, gg))), int(max(0, min(255, b))), int(a)))

def chunk(tag, data):
    return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)

png = b"\x89PNG\r\n\x1a\n"
png += chunk(b"IHDR", struct.pack(">IIBBBBB", W, H, 8, 6, 0, 0, 0))
png += chunk(b"IDAT", zlib.compress(bytes(px), 9))
png += chunk(b"IEND", b"")

with open(os.path.join(OUT, "icon.png"), "wb") as f:
    f.write(png)

# 顺带出一份 32x32 供窗口小图标使用（简单盒式降采样）
small = bytearray()
f = 8
for y in range(32):
    small.append(0)
    for x in range(32):
        acc = [0, 0, 0, 0]
        for dy in range(f):
            for dx in range(f):
                i = ((y * f + dy) * (W * 4 + 1)) + 1 + (x * f + dx) * 4
                for k in range(4):
                    acc[k] += px[i + k]
        small += bytes(int(v / (f * f)) for v in acc)

png2 = b"\x89PNG\r\n\x1a\n"
png2 += chunk(b"IHDR", struct.pack(">IIBBBBB", 32, 32, 8, 6, 0, 0, 0))
png2 += chunk(b"IDAT", zlib.compress(bytes(small), 9))
png2 += chunk(b"IEND", b"")
with open(os.path.join(OUT, "32x32.png"), "wb") as fh:
    fh.write(png2)

print("icon.png", os.path.getsize(os.path.join(OUT, "icon.png")), "bytes")
