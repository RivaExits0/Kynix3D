# Kynix3D

[English](README.md) · **Türkçe**

**Ajanlar için, yükü olmadan bir Blender: tamamen shell'den sürülebilen,
create → render → validate → export döngüsü etrafında kurulu, başsız (headless),
yalnızca CPU ile çalışan bir Python 3D modelleme araç seti.**

Bir model, `build()` fonksiyonu isimlendirilmiş parçalardan oluşan bir `Model`
döndüren bir Python dosyasıdır (`model.py`) ve tüm boyutlar milimetredir. GUI ve
GPU gerekmez: sayıları kodda düzenlersiniz, sonucu *görmek* için bir PNG ekran
görüntüsü render edersiniz, doğrulamayı çalıştırırsınız ve bir mesh ya da CAD
dosyası dışa aktarırsınız.

![Kynix3D ile render edilmiş kılıç propu örneği](examples/sword_prop/preview.png)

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

# Ajan/MCP entegrasyonu (opsiyonel; çekirdek CLI onsuz da çalışır)
pip install -e ".[mcp]"

# Kurulu olanı ve aktif backend'i kontrol edin
kynix3d model doctor
```

Hafif kurulum ~1 dakikalık yoldur. Aynı döngüyü iki yüzeyden sürebilirsiniz:
**sahne projeleri** (`scene.json` işlem günlüğü, komutlarla düzenlenir) ve
**`model.py` betikleri** (`build() -> Model`, tüm örneklerin biçimi):

```sh
# Sahne-editör yüzeyi
kynix3d create my_box && cd my_box
kynix3d add cube --name body --size 40 20 12 --at 0 0 6
kynix3d screenshot -o preview.png
kynix3d check
kynix3d export -o my_box.stl

# model.py yüzeyi
kynix3d model new my_box2
kynix3d model render my_box2/model.py -o preview.png
kynix3d model validate my_box2/model.py
kynix3d model export my_box2/model.py -o my_box2.stl
```

Veya hiçbir şey iskelelemeden paketlenmiş bir örneği doğrudan çalıştırın:

```sh
kynix3d model render examples/sword_prop/model.py -o preview.png
kynix3d model views examples/sword_prop/model.py -o sheet.png
kynix3d model validate examples/bracket/model.py
kynix3d model export examples/box_with_lid/model.py -o box_with_lid.step   # [cad] backend'i gerekir
```

## Bir model nasıl çalışır

`model.py`, bir `kynix3d.Model` döndüren `build()` fonksiyonunu tanımlar.
Parçalar, primitifler ve boolean işlemleriyle kurulmuş isimlendirilmiş katılardır;
parça adları, CLI'nin geometriye geri dönüş yoludur (`--only lid`,
`--highlight knob:#ff0000`, parça başına export vb.).

```python
from kynix3d import Model, box, cylinder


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
| `--backend auto\|build123d\|mesh` | Geometri backend'i. Varsayılan: `auto` veya ayarlıysa `$KYNIX3D_BACKEND`. `auto`, build123d'yi tercih eder ve OpenCascade yoksa mesh backend'ine düşer. |
| `--tolerance FLOAT` | mm cinsinden mesh teselasyon toleransı (varsayılan `0.1`). Küçük = daha ince mesh, büyük dosyalar. |
| `--verbose` | Hata durumunda tek satırlık mesaj yerine tam traceback göster. |

Kullanıcı hataları stderr'e tek satırlık bir `error: ...` mesajı basar ve `2`
koduyla çıkar. Doğrulama başarısızlıkları `1` koduyla çıkar.

İki CLI yüzeyi aynı geometri/render/validate/export çekirdeğini paylaşır.
Kesin bayraklar için `kynix3d <komut> --help` çalıştırın.

**Sahne editörü** (`scene.json` üzerinde; `--project DIR` ile başka proje):

| Komut | Amaç |
|---|---|
| `kynix3d create NAME` | Yeni sahne projesi (atomik kayıt, monoton `revision`). |
| `kynix3d add cube\|cylinder\|sphere\|cone\|torus\|polygon\|wedge\|pipe --name N …` | Primitif parça ekle. |
| `kynix3d subtract\|union\|intersect HEDEF ARAÇ` | Boolean işlemler (araç parça tüketilir). |
| `kynix3d move\|rotate\|scale\|rename\|duplicate\|delete\|color` | Parça düzenleme; her düzenleme işlem günlüğüne yazılır (undo/redo). |
| `kynix3d list [--json]` / `kynix3d info PARÇA [--json]` | Parça özeti / tek parça boyutları (`scene_revision` dahil). |
| `kynix3d screenshot -o PNG` / `kynix3d views -o PNG` | Tek görünüm / 3x3 temas tablosu (`--view`, `--only/--hide/--highlight`, `--section`, `--wireframe`, `--bbox`, `--focus`, `--zoom/--distance`). |
| `kynix3d check [--json] [--strict]` / `kynix3d lint` | Sahneyi doğrula. |
| `kynix3d repair` | Gerçekten çakışan parçaları ayır (geçmişe yazılır; kasten çakışan modellerde körlemesine çalıştırma). |
| `kynix3d export -o OUT [--fused\|--per-part]` | STL/STEP/GLB/OBJ/3MF dışa aktar. |
| `kynix3d undo\|redo\|history`, `kynix3d batch DOSYA` | Geçmiş ve toplu komut dosyaları. |
| `kynix3d projects\|use\|…`, `kynix3d serve` | Çalışma alanı projeleri; tarayıcı görüntüleyici sunucusu. |

**model.py betikleri** (`kynix3d model …`):

| Komut | Amaç |
|---|---|
| `kynix3d model new NAME` | `NAME/model.py` + `README.md` iskelesi. |
| `kynix3d model render MODEL -o PNG` | Tek PNG görünümü (`--view`, `--az/--el`, `--size`, `--only/--hide/--highlight`, `--clip`, `--wireframe`, `--bbox`, `--focus`). **PNG'yi açıp bakın.** |
| `kynix3d model views MODEL -o PNG` | 3x3 temas tablosu. |
| `kynix3d model validate MODEL [--json] [--strict]` | Su geçirmezlik/hacim/boyut hataları + ince özellik ve çakışma uyarıları; fail ise çıkış `1`. |
| `kynix3d model info MODEL [--json]` | Parça boyutları, hacimler, yüzler, su geçirmezlik. |
| `kynix3d model build MODEL [-o OUT]` | Özet + geçerlilik; istenirse export. |
| `kynix3d model export MODEL -o OUT [--fused\|--per-part]` | Dışa aktarım (format `-o` uzantısından). |
| `kynix3d model doctor [--json]` | Python/bağımlılık sürümleri + aktif backend. |

İnceleme bayraklarıyla render örneği:

```sh
kynix3d model render model.py -o preview.png --view iso \
    --only body,lid --highlight knob:#ff0000 --bbox

kynix3d model render model.py -o section.png --clip z<12 --wireframe
```

## MCP sunucusu (ajan-öncelikli)

```sh
pip install -e ".[mcp]"
kynix3d-mcp --workspace ./my_project        # veya KYNIX3D_MCP_WORKSPACE
```

MCP istemci yapılandırması (stdio):

```json
{
  "mcpServers": {
    "kynix3d": {
      "command": "kynix3d-mcp",
      "args": ["--workspace", "./my_project"]
    }
  }
}
```

Tüm yollar çalışma alanı köküne göreli ve sınırlıdır (kaçışlar reddedilir),
yazmalar atomiktir, düzenlemeler etag kontrollü birebir snippet değişimidir.
Araçlar: `kynix_create`, `kynix_read`, `kynix_edit`, `kynix_list_files`,
`kynix_check`, `kynix_get_info`, `kynix_measure`, `kynix_preview`
(içerik-hash'li render önbelleği), `kynix_export`, `kynix_interference`,
`kynix_section`, `kynix_mass_properties`, `kynix_print_report`,
`kynix_clear_cache`, ayrıca semantik sahne düzenleme araçları
(`kynix_add_part`, `kynix_move_part`, `kynix_rotate_part`, `kynix_scale_part`,
`kynix_delete_part`, `kynix_rename_part`, `kynix_set_color`, `kynix_boolean`,
`kynix_undo`, `kynix_redo`, `kynix_distance`) ve animasyon araçları
(`kynix_keyframe`, `kynix_export_animation`). `mcp` paketi opsiyoneldir;
çekirdek CLI onsuz çalışır.

## Çıktı biçimleri

| Biçim | Üreten | Notlar |
|---|---|---|
| PNG | `render`, `views` | İnsanlar veya ajanlar tarafından görsel inceleme için başsız ekran görüntüleri (CPU z-buffer rasterizörü). |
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
| `build123d` | `--backend build123d`, `$KYNIX3D_BACKEND=build123d` veya kuruluysa `auto` | Kesin OpenCascade katıları, STEP export, fillet/chamfer. Ağırdır: birkaç yüz MB kurulum. |
| `mesh` | `--backend mesh`, `$KYNIX3D_BACKEND=mesh` veya `auto` yedeği | trimesh + manifold3d ile hafif mesh'ler. STL/GLB/OBJ export, render, doğrulama. STEP yok, fillet/chamfer yok. |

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
  Kynix3D; primitifler, boolean'lar ve poligon ekstrüzyonlarıyla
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
├── src/kynix3d/
│   ├── cli.py               # scene CLI + model komutları
│   ├── model.py             # Model / Part kapları (isimlendirilmiş parçalar, mm)
│   ├── shapes.py            # Shape sarmalayıcı, primitifler, boolean'lar, dönüşümler
│   ├── backends.py          # backend seçimi (auto / build123d / mesh, $KYNIX3D_BACKEND)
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

Uygulandı: sahne editörü + işlem günlüğü, model.py iş akışı, tarayıcı
görüntüleyici, render önbellekli MCP sunucusu.

Planlanan yönler — **uygulanmadı**:

- Kenar seçmeli fillet/chamfer (şu an tüm kenarlar).
- Sahne işlem günlüğünde animasyon/anahtar kareler.
- Parça renginin ötesinde zengin malzemeler.
- Serbest biçim/heykel modelleme (bkz. "Dürüst sınırlamalar" — bunun için Blender kullanın).

## Lisans

MIT — bkz. [LICENSE](LICENSE). Copyright © 2026 Kynix3D contributors.
