# Doichi3D

[English](README.md) · **Türkçe**

**Ajanlar için, yükü olmadan bir Blender: tamamen shell'den sürülebilen,
create → render → validate → export döngüsü etrafında kurulu, başsız (headless),
yalnızca CPU ile çalışan bir Python 3D modelleme araç seti.**

Bir model, `build()` fonksiyonu isimlendirilmiş parçalardan oluşan bir `Model`
döndüren bir Python dosyasıdır (`model.py`) ve tüm boyutlar milimetredir. GUI ve
GPU gerekmez: sayıları kodda düzenlersiniz, sonucu *görmek* için bir PNG ekran
görüntüsü render edersiniz, doğrulamayı çalıştırırsınız ve bir mesh ya da CAD
dosyası dışa aktarırsınız.

![Doichi3D ile render edilmiş kılıç propu örneği](examples/sword_prop/preview.png)

*[`examples/sword_prop/model.py`](examples/sword_prop/model.py) içindeki kılıç propu
— namlu (blade), siper (crossguard), kabza (grip) ve topuz (pommel) — başsız
olarak PNG'ye render edilmiştir. Yalnızca bir sergileme propudur; herhangi bir
mekanizması yoktur.*

## Hızlı başlangıç

Python 3.10 veya üzeri gerekir. Bu repodan:

```sh
# Hafif kurulum (mesh backend'i: STL/GLB/OBJ, render, doğrulama)
pip install -e .

# Tam kurulum (build123d/OpenCascade ekler: kesin CAD katıları, STEP, fillet/chamfer)
# Birkaç yüz MB indirir — bkz. "Dürüst sınırlamalar".
pip install -e ".[cad]"

# Kurulu olanı ve aktif backend'i kontrol edin
doichi3d doctor
```

Hafif kurulum ~1 dakikalık yoldur. Bir model iskelesi oluşturup tam döngüyü çalıştırın:

```sh
doichi3d new my_box
cd my_box

doichi3d render model.py -o preview.png
doichi3d validate model.py
doichi3d build model.py
doichi3d export model.py -o my_box.stl
```

Veya hiçbir şey iskelelemeden paketlenmiş bir örneği doğrudan çalıştırın:

```sh
doichi3d render examples/sword_prop/model.py -o preview.png
doichi3d views examples/sword_prop/model.py -o sheet.png
doichi3d validate examples/bracket/model.py
doichi3d export examples/box_with_lid/model.py -o box_with_lid.step   # [cad] backend'i gerekir
```

## Bir model nasıl çalışır

`model.py`, bir `doichi3d.Model` döndüren `build()` fonksiyonunu tanımlar.
Parçalar, primitifler ve boolean işlemleriyle kurulmuş isimlendirilmiş katılardır;
parça adları, CLI'nin geometriye geri dönüş yoludur (`--only lid`,
`--highlight knob:#ff0000`, parça başına export vb.).

```python
from doichi3d import Model, box, cylinder


def build() -> Model:
    m = Model("my_box")

    # Hollow body: outer box minus an inner cavity (open at the top).
    body = box(40, 20, 12) - box(34, 14, 10, at=(0, 0, 2))
    m.add("body", body)

    # Lid sitting on the body's top face.
    lid = box(42, 22, 3, at=(0, 0, 7.5))
    m.add("lid", lid)

    # Knob on the lid (cylinders run along Z by default).
    knob = cylinder(4, 4, at=(0, 0, 11))
    m.add("knob", knob)

    return m


if __name__ == "__main__":
    model = build()
    print("parts:", ", ".join(model.names))
```

Yapı taşları:

- **Primitifler:** `box`, `cylinder`, `sphere`, `cone`, `torus`,
  `extrude_polygon` — `at=` verilmediği sürece orijin merkezlidirler;
  silindirler ve koniler, `axis=` aksi söylenmedikçe +Z boyunca uzanır.
- **Boolean'lar:** `a + b` (birleşim), `a - b` (çıkarma), `a & b` (kesişim)
  veya isimlendirilmiş metotlar `.union()`, `.cut()`, `.intersect()`.
  İşlemler yeni şekiller döndürür; alıcı değişmez.
- **Dönüşümler:** `.translate((x, y, z))` ve `.rotate(axis, degrees)`.
- **Yalnızca CAD'de son işlemler:** `.fillet(radius)` ve `.chamfer(length)`,
  kenarları yalnızca build123d backend'inde yuvarlar/eğler (tüm kenarlar;
  bkz. sınırlamalar).
- **Birimler her zaman milimetredir.** `Model`, başka bir birim ayarını reddeder.

## Komut referansı

Tüm alt komutlar şu ortak seçenekleri paylaşır (alt komut adından sonra kabul edilir):

| Bayrak | Anlamı |
|---|---|
| `--backend auto\|build123d\|mesh` | Geometri backend'i. Varsayılan: `auto` veya ayarlıysa `$DOICHI3D_BACKEND`. `auto`, build123d'yi tercih eder ve OpenCascade yoksa mesh backend'ine düşer. |
| `--tolerance FLOAT` | mm cinsinden mesh teselasyon toleransı (varsayılan `0.1`). Küçük = daha ince mesh, büyük dosyalar. |
| `--verbose` | Hata durumunda tek satırlık mesaj yerine tam traceback göster. |

Kullanıcı hataları stderr'e tek satırlık bir `error: ...` mesajı basar ve `2`
koduyla çıkar. Doğrulama başarısızlıkları `1` koduyla çıkar.

| Komut | Amaç | Önemli seçenekler ve örnekler |
|---|---|---|
| `doichi3d new NAME [--dir DIR]` | Yeni proje iskelesi: `NAME/model.py` (başlangıç `build()`'i) ve kısa bir `README.md` oluşturur. | `doichi3d new my_box --dir projects` |
| `doichi3d build MODEL [-o OUT] [--format FMT]` | Modeli yükler ve kurar, özet basar (boyut, hacim, parça başına yüz/su geçirmezlik), geçersizse `1` ile çıkar. `-o` ayrıca dışa aktarır. | `doichi3d build model.py -o my_box.stl` |
| `doichi3d render MODEL -o PNG` | Tek başsız PNG görünümü render eder. | `--view front\|back\|right\|left\|top\|bottom\|iso\|iso_back` (varsayılan `iso`); `--az/--el` kamera açıları `--view`'i geçersiz kılar; `--size WIDTHxHEIGHT` (varsayılan `900x675`, en küçük `50x50`); `--distance MM` veya `--zoom FACTOR` (birbirini dışlar); `--focus PART` |
| `doichi3d render` (parça filtreleri) | İsimlendirilmiş parçaları gösterir, gizler veya vurgular; kesit ve sınırlayıcı kutu önizlemeleri. | `--only a,b` / `--hide c` (tekrarlanabilir, virgülle ayrılabilir); `--highlight PART[:COLOR]`; `--wireframe`; `--clip z<12` (örn. `z<12`, `x>=0`); `--bbox`; `--title TEXT` |
| `doichi3d views MODEL -o PNG` | 3x3 temas tablosu (contact sheet) PNG render eder (birden çok açı tek görüntüde). | `--size WIDTHxHEIGHT` (varsayılan `1500x1100`); `--only`, `--hide`, `--highlight` yukarıdaki gibi |
| `doichi3d validate MODEL` | Modelin gerçek, kapalı bir katı olup olmadığını kontrol eder: parça başına su geçirmezlik/sarım, sıfır hacim veya dejenere boyut, boş parçalar; ayrıca ince özellikler (< 0.8 mm) ve (best-effort) önemli parça çakışmaları için uyarılar. | Makineyle okunabilir çıktı için `--json`; `--strict` uyarılarda da başarısız olur |
| `doichi3d info MODEL` | Model/parça boyutlarını, hacimleri, yüz sayılarını ve su geçirmezlik durumunu basar — ya da ajanlar için JSON çıktısı verir. | `--json` |
| `doichi3d export MODEL -o OUT` | Modeli dışa aktarır. Format, `--format` verilmedikçe `-o` uzantısından çıkarılır. | `--format stl\|step\|glb\|obj`; `--fused` (tüm parçaları tek katıda birleştirir) veya `--per-part` (parça başına bir dosya, `-o` dizinine) — birbirini dışlar |
| `doichi3d doctor` | Python sürümünü, bağımlılık sürümlerini ve aktif backend'i basar; çekirdek bağımlılıklar yoksa veya backend hatalıysa `1` ile çıkar. | Belirli bir backend'i kontrol etmek için `--backend ...` |

İnceleme bayraklarıyla render örneği:

```sh
doichi3d render model.py -o preview.png --view iso \
    --only body,lid --highlight knob:#ff0000 --bbox

doichi3d render model.py -o section.png --clip z<12 --wireframe
```

## Çıktı biçimleri

| Biçim | Üreten | Notlar |
|---|---|---|
| PNG | `render`, `views` | İnsanlar veya ajanlar tarafından görsel inceleme için başsız ekran görüntüleri (matplotlib, yalnızca CPU). |
| STL | `export`, `build -o` | Mesh biçimi; her iki backend'de de çalışır. Çok parçalı montajlar tek mesh'te birleşir. |
| OBJ | `export`, `build -o` | Mesh biçimi; her iki backend'de de çalışır. |
| GLB | `export`, `build -o` | Mesh sahnesi; biçimin izin verdiği yerde parça adlarını korur. Her iki backend'de de çalışır. |
| STEP (`.step` / `.stp`) | `export`, `build -o` | Kesin CAD katıları. **Yalnızca build123d backend'i** — mesh backend'inde açık bir mesajla başarısız olur. |

Export modları: assembly (varsayılan — parçalar, biçimin izin verdiği yerde
ayrı kalır), `--fused` (önce her şeyi tek katıda birleştirir) ve `--per-part`
(isimlendirilmiş parça başına bir dosya).

## Backend'ler

| Backend | Seçildiği yol | Sağladıkları |
|---|---|---|
| `build123d` | `--backend build123d`, `$DOICHI3D_BACKEND=build123d` veya kuruluysa `auto` | Kesin OpenCascade katıları, STEP export, fillet/chamfer. Ağırdır: birkaç yüz MB kurulum. |
| `mesh` | `--backend mesh`, `$DOICHI3D_BACKEND=mesh` veya `auto` yedeği | trimesh + manifold3d ile hafif mesh'ler. STL/GLB/OBJ export, render, doğrulama. STEP yok, fillet/chamfer yok. |

Bir modeldeki tüm şekiller aynı backend'den gelmelidir; bunları karıştırmaya
kalkarsanız loader ve `Shape` işlemleri açık bir hata verir.

## Örnekler

Her örnek, render edebileceğiniz, doğrulayabileceğiniz ve dışa
aktarabileceğiniz tek bir `model.py`'dir:

| Örnek | Neyi gösteriyor |
|---|---|
| `examples/box_with_lid/` | Kapak, tutamak ve ayakları olan içi boş kutu (boolean çıkarma, birleştirilmiş alt parçalar). |
| `examples/bracket/` | Destek nervürleri ve delikleri olan L köşebent; CAD backend'inde fillet'li, mesh backend'inde keskin kenarlı. |
| `examples/hinge/` | Montajlanmış mafsallı menteşe: iki kanat, delinmiş mafsal gövdeleri, pim ve kapaklar — çakışma yerine boşluklu ayrı parçalar. |
| `examples/screw_cap/` | Dışında döndürülmüş kabza çıkıntıları olan içi boş vidalı kapak. |
| `examples/sword_prop/` | Sergileme kılıcı propu: oluklu ekstrüde namlu profili, siper, sarılmış kabza ve topuz. |

## Dürüst sınırlamalar

- **CAD backend'i büyüktür.** build123d/OpenCascade birkaç yüz MB'dir ve
  kurulması da çalıştırılması da CPU açısından ağırdır. Bulunamadığı
  makinelerde (küçük CI runner'ları, bazı ARM/Android ortamları) `auto`,
  mesh backend'ine düşer — iki backend'in olmasının nedeni budur ama STEP ve
  fillet'lerin çalıştığınız yerde bulunamayabileceği anlamına da gelir.
- **STEP, fillet ve chamfer yalnızca CAD backend'indedir.** Mesh backend'i
  (trimesh + manifold3d) yalnızca STL/GLB/OBJ dışa aktarır ve orada
  `.fillet()` / `.chamfer()` hata verir. v0.1'de fillet/chamfer bir şeklin
  *tüm* kenarlarına uygulanır — henüz kenar başına seçim yoktur.
- **Keskin yüzeyli mekanik parçalar tatlı noktadır; organik şekiller değildir.**
  Doichi3D; primitifler, boolean'lar ve poligon ekstrüzyonlarıyla
  modellendiğinden köşebentler, muhafazalar, kapaklar, menteşeler ve benzeri
  mekanik parçalar iyi çalışır. Heykel (sculpting), altbölme yüzey
  (subdivision-surface) veya serbest form modelleme iş akışı yoktur.
- **Yalnızca CPU'lu, başsız render.** Önizlemeler, foto-gerçekçi render'lar
  değil, inceleme amaçlı matplotlib PNG ekran görüntüleridir. `--clip` gerçek
  bir boolean kesit değil, kaba bir kesit önizlemesidir (yüzler filtrelenir).
- **Mesh doğruluğu `--tolerance`'a bağlıdır.** Teselasyon yaklaşıktır; mesh
  backend'indeki (ve her iki backend'den STL/GLB/OBJ export'larındaki) eğri
  yüzeyler seçilen toleransta (varsayılan 0.1 mm) fasetlidir.
- **Doğrulama bir sağlamlık kontrolüdür, garanti değildir.** Açık/su geçirmez
  olmayan katıları, sıfır hacmi, dejenere boyutları, tutarsız sarımı, çok
  ince özellikleri ve muhtemel çakışmaları (best-effort, uyarı düzeyinde)
  yakalar. Boşlukları, toleransları, baskı yönünü veya bir parçanın diğerine
  gerçekten uyup uymadığını kontrol etmez.
- **Model başına tek backend, yalnızca milimetre.** Farklı backend'lerden
  gelen şekiller tek modelde birleştirilemez ve birimler baştan sona mm'ye
  sabittir.

## Repo yapısı

```text
.
├── src/doichi3d/
│   ├── cli.py               # doichi3d new|build|render|views|validate|export|info|doctor
│   ├── model.py             # Model / Part kapları (isimlendirilmiş parçalar, mm)
│   ├── shapes.py            # Shape sarmalayıcı, primitifler, boolean'lar, dönüşümler
│   ├── backends.py          # backend seçimi (auto / build123d / mesh, $DOICHI3D_BACKEND)
│   ├── backend_build123d.py # kesin CAD katıları, STEP, fillet/chamfer (OpenCascade)
│   ├── backend_mesh.py      # hafif mesh backend'i (trimesh + manifold3d)
│   ├── render.py            # başsız PNG render'lar ve 3x3 temas tabloları
│   ├── validate.py          # su geçirmezlik / boyut / çakışma kontrolleri, JSON raporu
│   ├── export.py            # STL / STEP / GLB / OBJ export (assembly, fused, per-part)
│   └── loader.py            # model.py'yi yükler ve build()'i çağırır
├── examples/
│   ├── box_with_lid/  bracket/  hinge/  screw_cap/  sword_prop/
├── tests/                   # CLI, primitif ve render testleri (pytest)
├── pyproject.toml           # paketleme; [cad] ve [test] extra'ları
└── LICENSE                  # MIT
```

Geliştirme: test extra'sını `pip install -e ".[test]"` ile kurun, sonra
`python -m pytest` çalıştırın.

## Yol haritası

Planlanan yönler — **v0.1'de uygulanmadı**:

- **MCP sunucusu** — model/render/validate/export döngüsünü MCP uyumlu AI
  istemcilerine araç olarak sunmak.
- **Tarayıcı görüntüleyici** — model'leri yalnızca render edilmiş PNG'lerle
  değil, tarayıcıda etkileşimli görüntülemek.

## Lisans

MIT — bkz. [LICENSE](LICENSE). Copyright © 2026 Doichi3D contributors.
