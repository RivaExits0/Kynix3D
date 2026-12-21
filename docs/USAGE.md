# Kynix3D kullanım senaryoları ve tarifler

Komutlar repo kökünden çalıştırılır. Birimler **mm**'dir. Döngü her zaman
aynıdır: `info` → `render`/`views` → **PNG'yi açıp bakmak** → `validate` →
`export`. Yeşil çıkış kodu tek başına yeterli değildir; her anlamlı
değişiklikten sonra yeniden render edip görüntüyü inceleyin.
Kullanılabilir hata mesajları `error: ...` olarak tek satır yazılır ve çıkış
kodu **2** olur; `validate`/`build` doğrulama başarısızlığı **1** ile biter.
Tam traceback için alt komutun sonuna `--verbose` ekleyin.

## 1. Uçtan uca döngü: “kapağıyla 40x20x10 kutu”

Bitmiş örneği önce olduğu gibi inceleyin (`body`, `lid`, `knob`, `feet`;
gövde 60x40x25, 3 mm duvar):

```sh
kynix3d model info examples/box_with_lid/model.py --json
kynix3d model views examples/box_with_lid/model.py -o box_sheet.png
kynix3d model validate examples/box_with_lid/model.py
```

İsteğinizdeki ölçülere uyarlamak için yeni proje açıp, şablondaki sayıları
örneğin gövde/kapak hesabına göre değiştirin. `box()` merkezlidir; 3 mm
duvar için 40x20x10 gövdede oyuk 34x14 olur, kapak her kenardan 1 mm taşar:

```python
from kynix3d import Model, box, cylinder

def build() -> Model:
    m = Model("kutu40")
    # Gövde: dış kutu - üstten açık oyuk (3 mm taban ve duvar)
    body = box(40, 20, 10) - box(34, 14, 8, at=(0, 0, 2))  # oyuk üstten 1 mm taşar
    m.add("body", body)
    # Kapak: gövde üstüne (z 5..9) oturan 42x22x4 plaka
    m.add("lid", box(42, 22, 4, at=(0, 0, 7)))
    # Topuz: kapağın üstünde (z 9..15)
    m.add("knob", cylinder(3, 6, at=(0, 0, 12)))
    # Ayaklar: dört silindir tek parça olarak birleştirilir
    feet = None
    for x in (-16, 16):
        for y in (-6, 6):
            foot = cylinder(3, 3, at=(x, y, -6.5))
            feet = foot if feet is None else feet.union(foot)
    m.add("feet", feet)
    return m
```

Adım adım komutlarla:

```sh
kynix3d model new kutu40
# kutu40/model.py içindeki build() gövdesini yukarıdakiyle değiştirin
kynix3d model info kutu40/model.py            # parça ölçüleri ve hacimler
kynix3d model render kutu40/model.py -o kutu40/preview.png --bbox
kynix3d model views kutu40/model.py -o kutu40/sheet.png
kynix3d model validate kutu40/model.py        # watertight vb.; FAIL ise düzeltin
kynix3d model export kutu40/model.py -o kutu40/kutu40.stl
```

`--bbox`, görüntüye sınırlayıcı kutuyu ve toplam `X x Y x Z mm` ölçüsünü
yazar; boyutun 42x22x23 olduğunu (kapak taşması + topuz + ayaklarla)
oradan doğrulayın.

## 2. Senaryo: “kılıç prop'u yap”

Örnek: `examples/sword_prop/model.py` — parçalar `blade`, `guard`, `grip`,
`pommel`; bıçak +X boyunca uzanır, tüm parçaların merkez çizgisi `z=11.2`.

```sh
kynix3d model views examples/sword_prop/model.py -o sword_sheet.png
kynix3d model validate examples/sword_prop/model.py
kynix3d model info examples/sword_prop/model.py --json
```

Contact sheet 3x3'tür: `iso / front / top · right / back / left ·
iso wireframe / iso clip z<mid / iso + bbox`. Panel panel kontrol edin:

- **iso:** genel silüet; uç, crossguard topları, sarılı sap ve topuz yerinde mi?
- **front:** bıçak bu açıdan kenarından görülür, ince bir şerit gibi çıkar —
  model hatası sanmayın, **top** paneliyle doğrulayın (bıçak profili
  tepeden okunur; fuller oluğu iso/wireframe panelinde görünür).
- **top:** bıçak ucu (+X), guard genişliği ve sap hizası.
- **wireframe:** fuller oluğunun ve grip sardığı torus halkalarının yüzleri.
- **clip:** `z<mid` kesiti, merkez çizgisini (`z=11.2`) kesip iç birleşimleri gösterir.
- **bbox:** toplam uzunluk; sap/guard/bıçak aynı çizgide değilse bir parçada
  `z` kayması vardır (hepsinde `11.2` olmalı).

Bu modelde topuz küresi sapa 0.5 mm gömülüdür; örtüşme topuz hacminin
~%1'i olduğu için `validate` uyarı vermez. Topuzu daha derine çekerseniz
(ör. merkez x=-54) örtüşme %5'i aşıp uyarı çıkar — o zaman aşağıdaki yakın
planla bakıp ya küreyi geri çekin ya da sapla birleştirin. Yakın planla teyit:

```sh
kynix3d model render examples/sword_prop/model.py -o sword_grip.png \
  --only grip,pommel --focus pommel --zoom 2 --bbox
kynix3d model render examples/sword_prop/model.py -o sword_top.png \
  --only blade --view top --focus blade --distance 110
```

Düzeltme seçenekleri — ayrı malzeme/renk gerekmiyorsa topuzu sapla tek
parçada birleştirin (`pommel` parçası kalkar):

```python
grip = grip.union(sphere(4.5, at=(-56, 0, 11.2)))
m.add("grip", grip)
# ayrı m.add("pommel", ...) satırını kaldırın
```

Yoksa küreyi x=-56'da (0.5 mm gömülü) tutmak yeterlidir.

Parçaların ayrı kalması gerekiyorsa (farklı baskı/malzeme) uyarıyı olduğu
gibi bırakın: `--strict` olmadan `validate` yine 0 ile biter. Sonra
sheet'i ve validate'i tekrar çalıştırın; tek parça baskı isterseniz bkz. §5.

## 3. Parça inceleme tarifleri (`render`)

`--only/--hide/--highlight` tekrarlanabilir ve virgülle de yazılabilir.
`views` yalnızca `--only/--hide/--highlight` ve `--size` kabul eder; odak,
zoom, clip, wireframe ve bbox panelleri sheet'te zaten vardır.

```sh
# Tek parça / birden çok parça
kynix3d model render examples/box_with_lid/model.py -o lid.png --only lid
kynix3d model render examples/box_with_lid/model.py -o ust.png --only lid,knob

# Parça gizleme (örn. ayakların altında kalanı görmek için)
kynix3d model render examples/box_with_lid/model.py -o nofeet.png --hide feet

# Vurgulama: belirtilen parça renkli, gerisi soluk/gri ve yarı saydam
kynix3d model render examples/sword_prop/model.py -o blade.png \
  --highlight 'blade:#ff0000'
kynix3d model render examples/sword_prop/model.py -o blade.png \
  --highlight 'blade:#ff0000' --highlight 'guard:#00aa00'

# Odak + yakınlaştırma (birlikte kullanılamaz: --zoom ya da --distance)
kynix3d model render examples/sword_prop/model.py -o pommel.png \
  --focus pommel --zoom 2
kynix3d model render examples/box_with_lid/model.py -o knob.png \
  --focus knob --distance 20        # çerçeve aralığı 20 mm

# Kesit önizleme (modeli değiştirmez; shell'de tırnak şart)
kynix3d model render examples/box_with_lid/model.py -o section.png \
  --only body --clip 'z<12.5'       # kapağın altında oyuğu görün
kynix3d model render examples/box_with_lid/model.py -o half.png --clip 'x>=0'

# Tel kafes, sınır kutusu ve ikisi birlikte
kynix3d model render examples/box_with_lid/model.py -o wire.png --wireframe
kynix3d model render examples/box_with_lid/model.py -o bbox.png --bbox
kynix3d model render examples/box_with_lid/model.py -o wire_bbox.png \
  --only body --wireframe --bbox --clip 'z<12.5'
```

Özel kamera: `--view` hazır açılar `front, back, right, left, top, bottom,
iso, iso_back` (varsayılan `iso`). `--az/--el`, yalnızca verilen eksende
`--view`'i ezer:

```sh
kynix3d model render examples/sword_prop/model.py -o custom.png --az 35 --el 20
kynix3d model render examples/sword_prop/model.py -o side.png --view front --el 15
kynix3d model render examples/box_with_lid/model.py -o big.png --size 1200x900
```

Notlar: `--focus` tek başına parçayı merkezler ama çerçeveyi büyütmez;
`--distance` mm cinsinden görünür aralıktır (küçük = yakın).
`--size WIDTHxHEIGHT`, en küçük 50x50.

## 4. Backend seçimi: `mesh` vs `build123d`

| | `mesh` (hafif) | `build123d` (CAD) |
|---|---|---|
| Ne | trimesh + manifold3d | build123d / OpenCascade |
| Boyut/hız | hafif, ARM/Android/CI'da çalışır | yüzlerce MB, CPU'ya ağır |
| `auto` | build123d yoksa devreye girer | kuruluysa `auto` bunu seçer |
| STEP | hayır | evet (`.step`/`.stp`) |
| Fillet/chamfer | hayır (`KynixError` fırlatır) | evet |
| STL/GLB/OBJ, render | evet | evet |

`examples/bracket/model.py`, fillet'i `try/except KynixError` ile sarar:
mesh backend'de keskin kenarlarla geçer, CAD backend'de yuvarlar. Mesh
backend'de silindir/koni pürüzsüzlüğü üretimde `segments=` (varsayılan 64)
ile ayarlanır; `--tolerance` CAD katılarının teselasyonunu etkiler, mesh
fasetlerini inceltmez.

```sh
kynix3d model doctor                                   # kurulu backend/deps
kynix3d model render examples/bracket/model.py -o bracket.png --backend mesh
KYNIX3D_BACKEND=mesh kynix3d model render examples/bracket/model.py -o bracket.png
KYNIX3D_BACKEND=build123d kynix3d model export examples/bracket/model.py -o bracket.step
kynix3d model export examples/bracket/model.py -o bracket.step --backend build123d
kynix3d model doctor --backend build123d
```

`--backend auto|build123d|mesh` alt komuttan **sonra** yazılır (örn.
`kynix3d model render ... --backend mesh`); `KYNIX3D_BACKEND` aynı değerleri
alır ve `--backend` varsa onu ezer. Geçerli değerler dışındaki her şey
`unknown backend ...` hatası verir.

## 5. Export seçim tablosu

Format `-o` uzantısından çıkarılır (`.stl/.step/.stp/.glb/.obj`);
`--format stl|step|glb|obj` ile de verilebilir ama uzantıyla çelişemez.
STEP dışında tüm formatlar iki backend'de de çalışır.

| Amaç | Format | Komut |
|---|---|---|
| 3D baskı (slicer) | STL | `kynix3d model export kutu40/model.py -o kutu40/kutu40.stl` |
| CAD değişimi (FreeCAD/Fusion/…) | STEP | `... -o bracket.step --backend build123d` |
| Oyun / web / Blender | GLB | `kynix3d model export examples/sword_prop/model.py -o sword.glb` |
| Blender / genel mesh değişimi | OBJ | `kynix3d model export examples/sword_prop/model.py -o sword.obj` |

Varsayılan **assembly** modudur: parçalar, formatın izin verdiği ölçüde
ayrı kalır (GLB parça adlarını korur; STL tek dosyada birleşir). İki özel
mod (birbirleriyle kullanılamaz):

```sh
# --fused: tüm parçaları tek katıya birleştirip yazar.
# Tek parça baskı için. Parçalar gerçek hacimle örtüşmeli (~0,5-2 mm gömme);
# yalnızca yüz yüze temas, temiz tek gövdeye kaynaklanmayı garanti etmez.
kynix3d model export examples/sword_prop/model.py -o sword_one.stl --fused

# --per-part: parça başına bir dosya, -o bir dizindir.
# Ayrı baskı, malzeme veya montaj adımları için.
kynix3d model export examples/box_with_lid/model.py -o parts_stl --per-part
# -> parts_stl/body.stl, lid.stl, knob.stl, feet.stl
```

`build` komutu da tek adımda özet + export yapar:
`kynix3d model build kutu40/model.py -o kutu40/kutu40.stl`.
Teselasyon inceliği için `--tolerance` (mm, varsayılan 0.1) verilebilir;
CAD katılarında küçültmek yüzeyi pürüzsüzleştirip dosyayı büyütür. Mesh
backend fasetlerine etkisi yoktur (bkz. §4).

## 6. Hata giderme

| Mesaj (kısaltılmış) | Anlamı ve çözüm |
|---|---|
| `part is not watertight (open mesh); ...` | Boolean kapalı katı üretmedi; duvar/tabansız kesim, yüzle aynı hizada biten kesici veya temas etmeyen çıkarma. Kesimleri/kesişimleri düzeltin, `--wireframe` ve `--clip 'z<...'` ile bakın, `validate --json` çalıştırın. |
| `no part named 'x'; available parts: [...]` | Yanlış parça adı (büyük/küçük harf dahil). `kynix3d model info model.py --json` ile gerçek adlara bakın. |
| `duplicate part name 'x'; existing parts: [...]` | Aynı ad ikinci kez `m.add()` edildi. Adı benzersiz yapın ya da şekilleri tek parçada `union()` edin (örn. `feet`, `grip` deseni). |
| `STEP export needs the build123d ... backend` | STEP mesh backend'de olmaz. `pip install 'kynix3d[cad]'` kurup `--backend build123d` deneyin, ya da STL/GLB/OBJ kullanın. |
| `fillet/chamfer is not available in the mesh backend` | Yuvarlatma CAD ister. CAD backend'e geçin veya `bracket` örneğindeki gibi hatayı yakalayıp keskin kenarla devam edin. |
| `parts 'a' and 'b' overlap by ...% ... union them ... or move them apart` | Uyarı (hata değil; yalnızca `--strict` fail eder). Bileşik parça ise `union()` edin, ayrı montaj ise olduğu gibi bırakın. |
| `thin feature ... mm (< 0.8 mm)` | 0,8 mm'den ince öge; baskıda kırılabilir. Kalınlaştırın ya da görüntü amaçlı kabul edin. |
| `boolean operation produced no geometry (empty result)` / `part volume is zero` | Kesim her şeyi sildi ya da birleşim boş. Çıkarma aracını küçültün/taşın, ölçülerin `> 0` olduğunu kontrol edin. |
| `nothing to render: --only/--hide filtered out every part` | `--only` ve `--hide` birlikte her parçayı eledi. Birini kaldırın. |
| `clip ... removes every face; move the clip value or flip the comparison` | Kesim değeri modelin dışında. `info`/`--bbox` ölçüsüne göre değeri ayarlayın ya da `<`/`>=` yönünü çevirin. |
| `--distance and --zoom are alternatives; pass only one` | İkisini aynı anda vermeyin; yakınlık için tekini seçin. |
| `--fused and --per-part cannot be combined` | Tek çıktı modu seçin. |
| `cannot infer format from extension ...` / `output extension ... does not match --format ...` | Uzantısız/ad uyumsuz çıktı. `-o model.stl` gibi yazın ya da `--format`'ı kaldırın. |
| `--per-part output ... is a file, not a directory` | `--per-part` için `-o` dosya değil dizin olmalı. |
| `unknown backend 'x': expected 'auto', 'build123d' or 'mesh'` | Backend adını düzeltin (`KYNIX3D_BACKEND` dahil). |
| `model file not found: ...` | Yolu repo kökünden verin ya da `kynix3d model new <name>` ile oluşturun. |
| `... must define build() returning a kynix3d Model` | `model.py`'de `build()` (ya da `create()`/`make()`), `model`/`MODEL` değişkeni veya tek `Shape` döndüren fonksiyon gerekli. |
| `unknown view 'x'` / `cannot parse size ...` / `size is too small` | Hazır açılar: `front, back, right, left, top, bottom, iso, iso_back` (ya da `--az/--el`). Boyut biçimi `WIDTHxHEIGHT`, en az 50x50. |
| `highlight color '...' for part '...' is not a color` | `--highlight 'part:#ff0000'` biçiminde geçerli hex/renk adı kullanın. |
| `... already exists and is not empty; pick another name` (`new`) | Boş olmayan klasör var; başka ad ya da `--dir` seçin. |
| `part 'x' uses the ... backend but this model uses ...` | Parçalar/backend'ler karışmış. Tüm şekilleri aynı backend ile üretin (`KYNIX3D_BACKEND=...` ya da primitive'de `backend=`); iki backend'i aynı boolean ifadesinde karıştırmayın. |

Tanı için ilk adım hep aynıdır: `kynix3d model doctor`, sonra
`kynix3d model info model.py --json` ve `kynix3d model validate model.py`.
