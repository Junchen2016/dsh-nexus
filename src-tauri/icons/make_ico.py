import struct, zlib, os

D = os.path.dirname(os.path.abspath(__file__))
png = open(os.path.join(D, "icon.png"), "rb").read()

# 解析 PNG（假定 8-bit RGBA 非隔行）
pos = 8
w = h = 0
idat = b""
while pos < len(png):
    ln = struct.unpack(">I", png[pos:pos + 4])[0]
    tag = png[pos + 4:pos + 8]
    data = png[pos + 8:pos + 8 + ln]
    if tag == b"IHDR":
        w, h, bd, ct = struct.unpack(">IIBB", data[:10])
        assert bd == 8 and ct == 6, (bd, ct)
    elif tag == b"IDAT":
        idat += data
    pos += 12 + ln

raw = zlib.decompress(idat)
stride = w * 4
pixels = bytearray(w * h * 4)
prev = bytearray(stride)
p = 0
for y in range(h):
    ft = raw[p]; p += 1
    line = bytearray(raw[p:p + stride]); p += stride
    if ft == 1:
        for i in range(4, stride):
            line[i] = (line[i] + line[i - 4]) & 0xFF
    elif ft == 2:
        for i in range(stride):
            line[i] = (line[i] + prev[i]) & 0xFF
    elif ft == 3:
        for i in range(stride):
            a = line[i - 4] if i >= 4 else 0
            line[i] = (line[i] + ((a + prev[i]) >> 1)) & 0xFF
    elif ft == 4:
        for i in range(stride):
            a = line[i - 4] if i >= 4 else 0
            b = prev[i]
            c = prev[i - 4] if i >= 4 else 0
            pp = a + b - c
            pa, pb, pc = abs(pp - a), abs(pp - b), abs(pp - c)
            pr = a if (pa <= pb and pa <= pc) else (b if pb <= pc else c)
            line[i] = (line[i] + pr) & 0xFF
    pixels[y * stride:(y + 1) * stride] = line
    prev = line


def resize(n):
    out = bytearray(n * n * 4)
    f = w / n
    for y in range(n):
        for x in range(n):
            r = g = b = a = 0.0
            cnt = 0
            for dy in range(int(y * f), max(int(y * f) + 1, int((y + 1) * f))):
                for dx in range(int(x * f), max(int(x * f) + 1, int((x + 1) * f))):
                    i = (dy * w + dx) * 4
                    al = pixels[i + 3] / 255.0
                    r += pixels[i] * al
                    g += pixels[i + 1] * al
                    b += pixels[i + 2] * al
                    a += pixels[i + 3]
                    cnt += 1
            aa = a / cnt
            if aa <= 0:
                out[(y * n + x) * 4:(y * n + x) * 4 + 4] = b"\0\0\0\0"
            else:
                k = (a / 255.0)
                out[(y * n + x) * 4 + 0] = int(min(255, r / k))
                out[(y * n + x) * 4 + 1] = int(min(255, g / k))
                out[(y * n + x) * 4 + 2] = int(min(255, b / k))
                out[(y * n + x) * 4 + 3] = int(aa)
    return bytes(out)


def png_bytes(n, rgba):
    stride = n * 4
    raw2 = bytearray()
    for y in range(n):
        raw2.append(0)
        raw2 += rgba[y * stride:(y + 1) * stride]

    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)

    return (b"\x89PNG\r\n\x1a\n"
            + chunk(b"IHDR", struct.pack(">IIBBBBB", n, n, 8, 6, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(bytes(raw2), 9))
            + chunk(b"IEND", b""))


# 多尺寸 PNG（Tauri 打包用）
for n in (32, 64, 128, 256, 512):
    data = pixels if n == w else resize(n)
    open(os.path.join(D, f"{n}x{n}.png"), "wb").write(png_bytes(n, data))

# ICO：32/64/128/256 四帧，BMP(DIB) 格式，经典 32bpp
sizes = [32, 64, 128, 256]
frames = []
for n in sizes:
    rgba = resize(n)
    # DIB: BITMAPINFOHEADER(40) + 高度*2 + 自底向上 BGRA + AND mask
    hdr = struct.pack("<IiiHHIIiiII", 40, n, n * 2, 1, 32, 0, n * n * 4, 0, 0, 0, 0)
    body = bytearray()
    for y in range(n - 1, -1, -1):
        for x in range(n):
            i = (y * n + x) * 4
            body += bytes((rgba[i + 2], rgba[i + 1], rgba[i + 0], rgba[i + 3]))
    mask_row = ((n + 31) // 32) * 4
    mask = bytearray()
    for y in range(n - 1, -1, -1):
        rowbits = bytearray(mask_row)
        for x in range(n):
            if rgba[(y * n + x) * 4 + 3] == 0:
                rowbits[x >> 3] |= 0x80 >> (x & 7)
        mask += rowbits
    frames.append((n, hdr + bytes(body) + bytes(mask)))

ico = struct.pack("<HHH", 0, 1, len(frames))
offset = 6 + 16 * len(frames)
dir_entries = b""
blobs = b""
for n, blob in frames:
    dir_entries += struct.pack("<BBBBHHII", 0 if n >= 256 else n, 0 if n >= 256 else n,
                               0, 0, 1, 32, len(blob), offset)
    offset += len(blob)
    blobs += blob

open(os.path.join(D, "icon.ico"), "wb").write(ico + dir_entries + blobs)
print("icon.ico", os.path.getsize(os.path.join(D, "icon.ico")), "bytes")
