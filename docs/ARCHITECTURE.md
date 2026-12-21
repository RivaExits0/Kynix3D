# Kynix3D mimarisi (v0.2.0)

Kynix3D, AI ajanlarının kullanacağı **başsız (headless), GUI'siz, GPU'suz**
bir 3B modelleme toolkit'idir. Kullanıcı bir Python dosyasında `build()`
fonksiyonunu yazar; bu fonksiyon primitiflerden ve boolean işlemlerden
oluşturulmuş, **isimlendirilmiş parçalardan** oluşan bir `Model` döndürür.
CLI daha sonra bu modeli render eder (PNG), doğrular (metin/JSON rapor) ve
dışa aktarır (STL/GLB/OBJ/STEP).

Mimarinin merkezinde tek bir fikir vardır: **kullanıcı modeli ile geometri
motoru arasında ince bir soyutlama katmanı** (`shapes.Shape` + `Backend`)
bulunur. Aynı `model.py` dosyası, kurulu motora göre ya *exact* CAD
katılarıyla (build123d/OpenCascade) ya da *tessellated* ağlarla
(trimesh/manifold3d) çalışır. Bu doküman, anlatımı `src/kynix3d/` altındaki
kodla birebir tutmak için yazılmıştır; kod ile doküman çelişirse kod esastır.

Paket düzeni:

```text
src/kynix3d/
  __init__.py            halka açık API (re-export)
  cli.py                 sahne-editör CLI'ı (create/add/check/screenshot/…)
  model_cli.py           `kynix3d model …` komutları (model.py iş akışı)
  commands.py            sahne komutları (işlem günlüğü uygulamaları)
  scene.py               scene.json: atomik kayıt, revision, şema doğrulama, replay
  workspace.py           çalışma alanı projeleri (isim doğrulama + containment)
  agent_workspace.py     ajan dosya erişimi: etag, atomik yazma, birebir düzenleme
  mcp_server.py          MCP araçları + içerik-hash'li render önbelleği ([mcp] extra)
  loader.py              model.py dosyasını içe aktarma
  model.py               Model / Part (isimlendirilmiş parçalar)
  shapes.py              Shape + primitifler (box, cylinder, ...)
  backends.py            backend seçimi + önbellek
  backend_build123d.py   exact CAD backend'i (OpenCascade)
  backend_mesh.py        hafif mesh backend'i (trimesh + manifold3d)
  rasterizer.py          CPU z-buffer rasterizörü (gölgeli PNG)
  render.py              başsız PNG render + 3x3 contact sheet
  validate.py            sayısal doğrulama raporu
  export.py              STL / STEP / GLB / OBJ / 3MF dışa aktarımı
  server.py              tarayıcı görüntüleyici sunucusu (SSE)
  errors.py              tek hata tipi: KynixError
```

## 1. Modül haritası

| Dosya | Sorumluluk | Öne çıkan semboller / bağımlılık |
|---|---|---|
| `__init__.py` | Paketin halka açık yüzeyi. `Model`, `Part`, `Shape`, primitifler, `get_backend`, `default_backend_name`, `KynixError` ve `__version__ = "0.2.0"` değerlerini re-export eder. Backend uygulamalarının kendileri buradan içe aktarılmaz (ağır bağımlılıklar lazily yüklenir). | `__all__` |
| `errors.py` | Tek ve yaprak (leaf) modül: hiçbir şey içe aktarmaz. Beklenebilen, kullanıcı/düzeltebilir her hata tek tip üzerinden yükseltilir; CLI bunları tek satır `error: ...` olarak basar. | `KynixError` |
| `backends.py` | Backend *seçimi* ve süreç içi önbellek. İstenen ismi çözer (bkz. §2.3), istenen backend'in sınıfını lazily kurar ve aynı örnekten önbelleğe alır. | `requested_backend()`, `get_backend()`, `default_backend_name()`, `_build123d_available()` |
| `shapes.py` | Geometri katmanının kullanıcıya görünen kısmı. `Shape` sarmalayıcısı native nesne + backend referansı taşır; primitif fonksiyonları backend'e delege eder, `at=`/`axis=` yerleşimini uygular, operatör sözdizimini (`+`, `-`, `&`, `\|`) sağlar. | `Shape`, `box`, `cylinder`, `sphere`, `cone`, `torus`, `extrude_polygon`, `_finish`, `_axis_vector` |
| `model.py` | İsimlendirilmiş parçalar kabı. Ekleme sırası korunur; isimlerin benzersizliği/boş olmaması, tek-backend kuralı ve mm zorunluluğu burada denetlenir. Parça renk paleti buradadır. | `Model`, `Part`, `PALETTE`, `Model.add/part/remove`, `bbox`, `volume_mm3`, `fused()`, `to_meshes()`, `to_scene()` |
| `loader.py` | `model.py` dosyasını `importlib.util` ile dinamik olarak yükler ve `build()/create()/make()` (veya modül düzeyi `model`/`MODEL`, ya da tek `Shape` döndüren çağrılabilir) üzerinden bir `Model` elde eder. `--backend` isteğini, model çalışırken `KYNIX3D_BACKEND`'i geçici ayarlayarak varsayılan-backend primitiflerine dayatır. Model dosyasının kendi hatalarını `KynixError`'a sarar. | `load_model()`, `_load_model_inner()`, `_forced_backend_env()`, `_load_module()`, `_call_builder()` |
| `backend_build123d.py` | Exact CAD backend'i. build123d/OpenCascade katılarını üretir; sürümler arası API farklarını dener/geri düşer; fillet/chamfer ve STEP yalnızca buradadır. | `Build123dBackend` (`name="build123d"`, `supports_step/supports_fillet=True`) |
| `backend_mesh.py` | Hafif backend. Native nesne bir `trimesh.Trimesh`'tir; boolean'lar manifold3d motoruyla trimesh üzerinden yapılır. STEP/fillet burada bilinçli olarak `KynixError` fırlatır. | `MeshBackend` (`name="mesh"`, `supports_step/supports_fillet=False`), `_frustum` |
| `rasterizer.py` | CPU z-buffer rasterizörü: perspektif yerine ortografik projeksiyon, barycentric interpolasyon, derinlik testli kenar çizgileri, kamera-uzayı ışıkları. | `render_scene()`, `_rasterize_triangles()` |
| `render.py` | Başsız render: parçaları tessellate edip rasterizer'a besler; isimli görünümler, gerçek boolean kesitli `--clip`, bbox ve 3x3 contact sheet buradadır. | `VIEWS`, `render_model()`, `contact_sheet()`, `parse_clip()`, `parse_highlight()`, `select_parts()` |
| `validate.py` | Sayısal doğrulama. Her parçayı tessellate eder, watertight/winding/hacim/boyut hataları ile ince-özellik ve örtüşme uyarıları üretir; JSON'a uygun rapor dict'i döndürür. | `validate_model()`, `THIN_MM = 0.8` |
| `export.py` | Biçim/mode çözümleme: uzantı + `--format` tutarlılığı, assembly/fused/per-part modları, STEP gate'i (`supports_step`). | `export_model()`, `_resolve_format()`, `_export_shapes()` |
| `cli.py` | `kynix3d` giriş noktası (`pyproject.toml`'deki `[project.scripts] kynix3d = "kynix3d.cli:main"`). Sahne-editör alt komutları + `model` alt uzayı; çıkış kodu semantiği. Ağır modüller komut fonksiyonlarının *içinde* içe aktarılır. | `main()`, `build_parser()` |
| `model_cli.py` | `kynix3d model new/render/views/validate/info/build/export/doctor` — model.py betik iş akışı. | `cmd_model_*` |
| `scene.py` | `scene.json` kalıcılığı: işlem günlüğü replay'i, atomik kayıt (temp+`os.replace`), monoton `revision`, `validate_operations()` şema denetimi. | `Scene`, `validate_operations()` |
| `commands.py` | Sahne komut uygulamaları; her komut scene.json okur, işler, atomik yazar. | `cmd_*`, `_build_all` (Scene'e delege) |
| `workspace.py` | Proje klasörleri + aktif proje; isim doğrulama ve containment tüm işlemlerde. | `create_project()`, `_project_dir()` |
| `agent_workspace.py` | Ajanlara sınırlı dosya erişimi: göreli yol zorunluluğu, traversal/symlink reddi, `sha256:` etag + `expected_etag`, atomik yazma, birebir snippet edit, boyut sınırı. MCP'siz çalışır. | `AgentWorkspace`, `AgentWorkspaceError` |
| `mcp_server.py` | MCP sunucusu: saf helper'lar + ince FastMCP/MCPServer adaptörü (SDK v1/v2 uyumlu, lazy import). Render cache anahtarı sahne içerik hash'i + parametrelerdir. | `create_server()`, `RenderCache`, `*_scene` helper'ları |
| `server.py` | Tarayıcı görüntüleyici: HTTP API + SSE; proje adı traversal denetimi burada da uygulanır. | `start_server()` |

Bağımlılık yönü (yukarıdan aşağıya; döngüleri önlemek için backend
uygulamaları ve render/validate/export modülleri ancak ihtiyaç duyulunca
içe aktarılır):

```text
cli ──> loader ──> model ──> shapes ──> backends ──(lazy)──> backend_build123d
 │          │         │          │             └───────(lazy)──> backend_mesh
 │          │         └──────────┴────> errors
 ├──> render    (model, errors; matplotlib/trimesh)
 ├──> validate  (model, errors)
 └──> export    (model, errors)
__init__.py hepsinin halka açık kısmını re-export eder
```

Notlar:

- `pyproject.toml`: çekirdek bağımlılıklar `numpy`, `trimesh`,
  `manifold3d`, `shapely`, `matplotlib`, `pillow`. `build123d` yalnızca
  opsiyonel `[cad]` extra'sıdır; MCP SDK da opsiyonel `[mcp]` extra'sıdır
  (çekirdek import/CLI ondan bağımsızdır). Paket `setuptools` ile `src/` altından
  bulunur; `requires-python = ">=3.10"`.
- `cli.build_parser()` argüman ayrıştırıcısını kurarken `render.VIEWS`'u
  içe aktarır; dolayısıyla CLI yardım yolu bile matplotlib'i yükler. Öte
  yandan `create`/`model doctor` yolları geometri hesaplamaz,
  `mcp_server` modülü MCP SDK'yı ancak `create_server()` çağrılınca yükler.

## 2. Backend soyutlama şeması

### 2.1 Genel görünüm

`Model` sınıfı `model.py`'dedir; `Shape` sınıfı `shapes.py`'dedir. İkisi
arasındaki ilişki şöyledir: bir `Model`, adı olan `Part`'lardan oluşur ve
her `Part` tek bir `Shape` taşır. Kullanıcının yazdığı primitif çağrıları ve
boolean'lar `Shape` üzerinden gider; `Shape` da her işi kendi `backend`
referansına delege eder.

Metin diyagramı:

```text
                kullanıcı dosyası (model.py)
                build() -> Model
                          │
                          ▼
        ┌──────────────────────────────────────────────┐
        │ model.py: Model                              │
        │   _parts: dict[str, Part]  (ekleme sıralı)   │
        │   Part(name, shape, color?)                  │
        └──────────────────┬───────────────────────────┘
                           │ her parça bir Shape
                           ▼
        ┌──────────────────────────────────────────────┐
        │ shapes.py: Shape                             │
        │   _obj    = backend'e özgü native nesne       │
        │   backend = Backend örneği                   │
        │   box()/cylinder()/...  -> Backend.<prim>()  │
        │   a + b / a - b / a & b / a | b                │
        │       -> Backend.union/cut/intersect         │
        │   translate/rotate/fillet/chamfer            │
        │       -> Backend.<...>(...)                  │
        │   volume_mm3/area_mm2/bbox                   │
        │       -> Backend.volume/area/bbox            │
        │   tessellate()/to_mesh()                     │
        │       -> Backend.tessellate -> (verts,faces) │
        └──────────────────┬───────────────────────────┘
                           │ aynı çağrı imzası
              ┌────────────┴─────────────┐
              ▼                          ▼
   ┌──────────────────────┐   ┌──────────────────────┐
   │ backend_build123d    │   │ backend_mesh         │
   │ Build123dBackend     │   │ MeshBackend          │
   │ native = build123d   │   │ native = trimesh     │
   │   katısı (OCCT B-rep)│   │   Trimesh (tessellated)│
   │ STEP ✓ fillet ✓      │   │ STEP ✗ fillet ✗      │
   │ supports_step=True   │   │ supports_step=False  │
   │ supports_fillet=True │   │ supports_fillet=False│
   └──────────────────────┘   └──────────────────────┘
              ▲                          ▲
              └────── backends.get_backend() ─────────┘
                        (önbellekli tek örnek)
```

### 2.2 Arayüz sözleşmesi (duck-typing)

Kodda soyut sınıf (`ABC`) veya `Protocol` **yoktur**; arayüz, iki backend
sınıfının ortak imzasından oluşan örtük (duck-typed) bir sözleşmedir.
`shapes.Shape` ve `export` modülü tam olarak şu sözleşmeye güvenir:

| Grup | Metot / öznitelik | İmza (özet) | Anlam |
|---|---|---|---|
| Kimlik | `name`, `supports_step`, `supports_fillet` | sınıf öznitelikleri | Backend adı ve yetenek bayrakları. `export.py` STEP gate'ini `supports_step` ile yapar. |
| Primitifler | `box` | `box(size: Vec3)` | Orijin-merkezli, eksenlere paralel kutu. |
| | `cylinder` | `cylinder(radius, height, sections=64)` | +Z boyunca, merkezi orijinde katı silindir. |
| | `sphere` | `sphere(radius)` | Merkezi orijinde küre. |
| | `cone` | `cone(r_bottom, r_top, height, sections=64)` | +Z boyunca frustum; `r_top=0` sivri konidir. |
| | `torus` | `torus(major_radius, minor_radius)` | XY düzleminde halka, eksen +Z. |
| | `extrude_polygon` | `extrude_polygon(points, height)` | XY poligonunu +Z'e `height` kadar süpürür (**z: 0..height**, örn. mesh backend'de `trimesh.creation.extrude_polygon`). |
| Transform | `translate` | `translate(obj, offset: Vec3)` | Yeni native nesne döndürür. |
| | `rotate` | `rotate(obj, axis: Vec3, angle_deg)` | Eksen **orijinden** geçer (bkz. §5.3), merkezden değil. |
| Boolean | `union`, `cut`, `intersect` | `<op>(a, b)` | İki native nesneyi birleştirir. |
| Kenar yumuşatma | `fillet`, `chamfer` | `fillet(obj, radius)`, `chamfer(obj, length)` | build123d: **tüm** kenarlar. mesh: `KynixError`. |
| Sorgu | `tessellate` | `tessellate(obj, tolerance=0.1) -> (vertices, faces)` | Render/validate/export'un tükettiği üçgen ağı. |
| | `volume`, `area`, `bbox` | `volume(obj)`, `area(obj)`, `bbox(obj) -> (min, max)` | Native nesne üzerinden; tessellation gerektirmez. |
| Export | `export_step` | `export_step(objects: list, path)` | **Yalnızca build123d'de vardır.** Mesh backend'de metot yoktur; `export.py` bunu `supports_step` gate'iyle hiç çağırmaz. |

Sözleşmenin iki ince noktası:

- `sections` parametresi her zaman konumlanarak iletilir (`shapes.py`:
  `be.cylinder(radius, height, sections)`). build123d backend'i bu
  parametreyi bilinçli olarak yoksayar (metot gövdesinde `# noqa: ARG002`);
  mesh backend'i kullanır.
- Desteklenmeyen yetenekler `AttributeError` yerine `KynixError`
  fırlatmalıdır (mesh'teki `fillet`/`chamfer` böyle yapar). Böylece CLI
  tek satırlık, düzeltilebilir hata mesajı üretebilir.

### 2.3 Backend seçimi

`backends.requested_backend()` şu önceliği uygular:

```text
açık argüman (CLI --backend / Model(backend=) / primitif backend= / loader)
  > ortam değişkeni KYNIX3D_BACKEND
  > "auto"
      auto = build123d içe aktarılabiliyorsa "build123d", değilse "mesh"
```

- Kabul edilen isimler yalnızca `auto`, `build123d`, `mesh`'tir; başkası
  `KynixError` olur (`backends.py` ve CLI `--backend` seçimleri).
- `get_backend()` süreç içinde önbellekler; backend örnekleri
  **stateless**'tır (build123d örneği yalnızca `bd` modül referansını
  saklar, mesh örneği hiç durum saklamaz). `_build123d_available()` sonucu
  da aynı önbellekte tutulur.
- `Model` backend'ini lazy çözer: `_backend_name` yoksa ilk `add()` edilen
  parçanın backend'i benimsenir. Model içindeki tüm parçalar aynı backend'i
  kullanmak zorundadır; tek istisna, hedefi `mesh` olan modele CAD şeklinin
  `Shape.to_mesh()` ile geri dönüşsüz çevrilmesidir (§5.6).

## 3. Veri akışı

Geometri **eager** (hemen) üretilir: primitif çağrısı native katıyı/ağı
hemen yapar, `+`/`-`/`&` operatörleri boolean'ı o anda çalıştırır. Bir
sahne grafiği (scene graph) veya parametrik geçmiş (history) saklanmaz;
`Shape` yalnızca güncel native nesneyi taşır.

```text
[1] CLI: cli._load(args)
      loader.load_model(path, backend=args.backend)
        └─ model.py çalıştırılır → build() → Model (Shape'ler native hazır)
                          │
        ┌─────────────────┴──────────────────┐
        ▼                                    ▼
[2a] MESH YOLU                        [2b] STEP YOLU (yalnız build123d)
Shape.to_mesh(tolerance)                export._export_shapes:
  = Backend.tessellate(obj, tol)          backend.export_step(
  -> (vertices, faces) numpy                 [shape._obj, ...], path)
  -> trimesh.Trimesh (seam welding +       ※ tessellation YOK:
        merge_vertices, degenerate temizliği   native OCCT katıları
        │                                  doğrudan STEP'e yazılır
        ├─> render.py: painter (global          (tek parça: doğrudan;
        │     depth-sort) -> Agg PNG             çok parça: Compound)
        ├─> validate.py: watertight /
        │     winding / faces kontrolleri
        └─> export.py (STL/GLB/OBJ):
              tek/fused -> mesh.export(path)
              assembly  -> Model.to_scene -> scene.export(path)
                           (GLB parça adlarını korur, STL birleştirir)
```

Adım adım:

1. **Yükleme.** `cli._load` önce `--tolerance > 0` olduğunu denetler, sonra
   `loader.load_model()`'i çağırır. Loader dosyayı benzersiz bir modül
   adıyla yükler, model dosyasının dizinini geçici olarak `sys.path`'e ekler
   (kardeş içe aktarımlar çalışsın diye), `build` → `create` → `make`
   sırasıyla çağrılabilir arar. Bir zorunlu konum argümanı varsa çağrı ona
   backend adı (`"auto"` varsayılan) geçirir. Hiçbiri yoksa modül düzeyi
   `model`/`MODEL` değişkenine, o da yoksa tek `Shape` döndüren çağrının
   sonucunu `"part"` adıyla saran `Model`'e bakılır; hiçbiri uymazsa
   açıklayıcı bir `KynixError` yükseltilir. Talep edilen backend,
   modelin `_backend_name`'i boşsa üzerine yazılır.
2. **Model kurma.** Kullanıcı kodu `box(...) - box(...) + cylinder(...)`
   gibi ifadelerle `Shape`'ler üretir; primitifler backend'i çözer,
   native nesneyi yapar, `_finish` ile önce `axis` rotasyonunu sonra `at`
   ötelemesini uygular. `Model.add("ad", shape)` parçayı tek-backend
   kuralıyla kabul eder.
3. **Mesh yolu.** Render, validate ve mesh-formatlı export, tüm
   backend'lerde aynı kapıdan geçer: `Shape.to_mesh(tolerance)` →
   `Backend.tessellate()` → `(vertices, faces)` → `trimesh.Trimesh`
   (`process=True`, `fix_normals()`). Boş tessellation (sıfır yüz)
   `KynixError`'dur. Hacim/alan/bbox sorguları bu yola girmez; native
   backend'den okunur (`build123d`: `obj.volume` vb., `mesh`: trimesh
   özellikleri).
4. **STEP yolu.** `export.py`, biçim `step` ise ve backend
   `supports_step` ise tessellation'ı tamamen atlar:
   `backend.export_step([s._obj for s in shapes], path)`. Tek nesne
   doğrudan, birden çok nesne build123d `Compound`'una sarılarak yazılır.
5. **Modlar.** `export_model` üç mod sunar:
   - *assembly* (varsayılan): parçalar ayrı kalır. Mesh biçimlerinde
     `Model.to_scene()` isimlendirilmiş sahneyi yazar; STEP'te compound'a
     girer (parça adları STEP'te korunmaz, bkz. §7).
   - *fused*: önce `Model.fused()` tüm parçaları native backend'de ardışık
     union ile tek katıya indirir, sonra 2a/2b dallanır.
   - *per-part*: `--per-part` ile her parça, güvenli dosya adı
     (`_safe_name`) altında ayrı dosyaya, tek-şekil dalından yazılır.
   - `--fused` ile `--per-part` birlikte verilemez.
6. **Format çözümleme.** Uzantıdan çıkarım: `.stl → stl`, `.step/.stp →
   step`, `.glb → glb`, `.obj → obj`. `--format` verilmişse uzantıyla
   çelişemez. Çıktı yolu bildirildiyse üst dizinler oluşturulur.

Toleransın akışı: CLI `--tolerance` (varsayılan `0.1`, mm) render,
validate ve export üzerinden `to_mesh`/`tessellate`'e ulaşır. build123d'de
gerçekten tessellation inceliğini belirler; **mesh backend'de etkisizdir**
(`MeshBackend.tessellate` toleransı yoksayar — çözünürlük inşa anında
sabitlenmiştir, bkz. §4 ve §7).

## 4. Neden iki backend?

| | `build123d` (OpenCascade) | `mesh` (trimesh + manifold3d) |
|---|---|---|
| Native temsil | Exact CAD katıları (OCCT B-rep) | Tessellated `trimesh.Trimesh` ağları |
| Eğriler | Analitik yüzeyler; kusursuz | İnşa anındaki `sections`/alt-bölme ile köşeli |
| STEP export | Var | Yok (açık `KynixError`) |
| `fillet`/`chamfer` | Var (v0.1'de tüm kenarlar) | Yok (`KynixError`) |
| Kurulum | `[cad]` extra; kodun kendi notuyla *"a few hundred MB, OpenCascade"* / doctor çıktısında *"~hundreds of MB, CPU heavy"* | Çekirdek kurulumun parçası |
| Tipik ortam | Masaüstü/CI'da exact CAD ve STEP gereken iş | ARM kartlar, Android/Termux, küçük CI runner'lar |

Gerekçe kodda da açıkça yazılıdır (`backends.py` modül açıklaması):
`auto` varsayılanı build123d'yi dener, OpenCascade yoksa mesh'e düşer.
Bunun nedeni, OpenCascade'in ağır bir yerel (native) kütüphane olması ve
her platformda/konteynerde (özellikle ARM tabanlı cihazlar, Android/Termux
ve bellek/disk kısıtlı küçük makineler) uygun bir tekerlek/derleme
bulunamamasıdır. Mesh backend'i çekirdek bağımlılıklar
(`numpy`, `trimesh`, `manifold3d`, `shapely`, `matplotlib`, `pillow`)
üzerinde çalıştığı için aynı `model.py` dosyası hafif ortamlarda da
render edilebilir, doğrulanabilir ve STL/GLB/OBJ olarak dışa
aktarılabilir.

Dürüst boyut notları:

- Kod tabanı çekirdek kurulumun toplam MB değerini **belirtmez**; bu
  doküman da uydurma bir sayı vermez. Sayı verilen tek yer `[cad]`
  extra'sıdır: *"a few hundred MB"* (`pyproject.toml` yorumu ve
  `backend_build123d.py` hata mesajı; `cli.doctor` da *"~hundreds of MB"*
  der).
- Mesh backend'i de tamamen saf Python değildir: `numpy`, `manifold3d`
  vb. yerel tekerleklere dayanır. Avantajı mutlak hafiflik değil, çekirdek
  kurulumla gelmesi ve OpenCascade zincirini gerektirmemesidir.
- `auto`'nun sessiz fallback'i davranış farkı yaratır: build123d'siz bir
  makinede aynı model mesh backend'le açılır; fillet/STEP isteği ancak o
  noktada hata verir. Fillet/STEP gerekiyorsa backend açıkça sabitlenmeli
  (veya `kynix3d model doctor` ile aktif backend doğrulanmalıdır).

## 5. Temel tasarım kararları

### 5.1 Birimler: her şey mm

`Model(..., units="mm")` tek kabul edilen değerdir; `units != "mm"`
`KynixError` fırlatır (`model.py`). Dönüşüm katmanı yoktur — tüm
parametreler, `bbox`, `volume_mm3`, `area_mm2`, `--tolerance` ve `--clip`
değerleri milimetre cinsindendir.

### 5.2 İsimli parçalar

Bir model, tek bir katı değil, **adı olan parçaların** kümesidir:

- Parça adları boş olamaz ve model içinde benzersizdir; yinelemede hata,
  mevcut adları listeler.
- Adlar; CLI filtrelerinin (`--only/--hide/--highlight/--focus`),
  doğrulama raporundaki `part` alanının, GLB sahne düğümlerinin ve
  `--per-part` dosya adlarının ortak anahtarıdır. Ajanın "kapağı gizle"
  diyebilmesinin tek yolu budur.
- `Part` opsiyonel `color` taşır; yoksa renk, ekleme sırasındaki konuma
  göre `PALETTE`'ten (10 renk, döngüsel) seçilir (`Model.color_of`).
  Ekleme sırası Python `dict`'inin koruma ettiği sıradır; bu yüzden
  renkler ve rapor sıraları deterministiktir.
- `Model.add()` kendini döndürür (zincirleme çağrı edilebilir); modeli
  değiştirir, `Shape` işlemleri ise değiştirmez (§5.4).

### 5.3 Orijin-merkezli primitifler

Neredeyse tüm primitifler **merkezi orijinde** üretilir; `at=(x,y,z)`
merkezi taşır, `axis=` yönü belirler:

| Primitif | Varsayılan yerleşim |
|---|---|
| `box(l, w, h)` | Merkez orijinde, eksenlere paralel |
| `cylinder(r, h)` / `cone(rb, rt, h)` | +Z boyunca, **z = −h/2..+h/2**; `axis="X"\|"Y"\|"Z"` veya 3-bileşenli yön (normalize edilir) |
| `sphere(r)` | Merkez orijinde |
| `torus(major, minor)` | XY düzleminde halka, eksen +Z |
| `extrude_polygon(points, h)` | **İstisna:** noktalar mutlak XY, gövde **z = 0..h** (merkezli değil) |

Bunun pratik sonuçları `shapes._finish`'te görünür: önce `axis`
rotasyonu, sonra `at` ötelemesi uygulanır. Ayrıca `Shape.rotate()`,
merkez etrafında değil **dünya orijini etrafında** döndürür — şekli
yerinde döndürmek önce döndürüp sonra taşımayı, radyal dizilimler ise
kasıtlı olarak "yörünge" davranışını kullanır.

### 5.4 Operatör sözdizimi ve Shape değiştirmezliği (immutability)

```python
body = box(40, 20, 12) - box(34, 14, 10, at=(0, 0, 2))   # cut
lid  = box(42, 22, 3, at=(0, 0, 7.5))
part = body + lid                                         # union
core = body & lid                                         # intersect (.cut/.union/.intersect de var)
```

- `a + b` union, `a - b` cut, `a & b` intersect; `a | b` de union'dır
  (`__or__ = union`, `shapes.py`). İsimli eşdeğerler: `.union()`,
  `.cut()`, `.intersect()`.
- Her işlem **yeni** `Shape` döndürür; alıcı değişmez. Aynı `Shape`
  güvenle birden çok parçada/boolean'da yeniden kullanılabilir. (Mesh
  backend dönüşümleri `obj.copy()` üzerinde çalışır; build123d
  işlemleri yeni native nesne üretir.)
- İki taraf farklı backend'dense `_check` `KynixError` fırlatır —
  sessiz dönüşüm yoktur. Tek dönüşüm yolu `Model.add`'deki CAD → mesh
  istisnasıdır (§5.6).
- Operatör önceliğine güvenmek yerine ara değişken/parantez önerilir;
  booleanlar ikili ve eager olduğundan istisna maliyeti anında görünür.

### 5.5 Çıkış kodu semantiği ve hata biçimi

CLI, ajanların makine gibi davranabilmesi için üç kodlu bir sözleşme
uygular (`cli.main`):

| Kod | Anlam | Kaynak |
|---|---|---|
| `0` | Başarı | Tüm komutların normal dönüşü |
| `1` | Doğrulama başarısızlığı (veya kırık ortam) | `validate` (`ok=false`; `--strict` ile uyarılar da), `build` (INVALID ise), `doctor` (çekirdek bağımlılık/aktif backend bozuksa) |
| `2` | Kullanım hatası | Kötü bayrak/argüman, bilinmeyen parça/görünüm, eksik dosya, model kodunun fırlattığı `KynixError`, alt komutsuz çağrı; `argparse` kendi hatalarında da 2 ile çıkar |

- Beklenebilen her hata tek satır `error: ...` olarak **stderr**'e
  yazılır; tam traceback yalnızca `--verbose` ile verilir. Beklenmedik
  Python hataları yakalanmaz (traceback ile yükselir) — sözleşme,
  yalnızca tasarlanmış hatalar içindir.
- `validate --json` başarısızlıkta da JSON rapor basar ve yine **1** ile
  çıkar: tüketici kodu değil, `ok`/`issues` alanlarını okumalıdır.
- `info --json`, aynı parça verisini `issues/ok/strict` alanları olmadan
  verir ve başarıda 0 ile çıkar; `build`/`info` ayrıca örtüşme kontrolünü
  atlar (yalnız `validate` uyarır).

### 5.6 Diğer kararlar: kod olarak model, eager hesaplama, tek backend

- **Model bir Python dosyasıdır** (`build()`), JSON/YAML sahne tanımı
  değildir. Döngüler ve parametreler model koduna yazılabilir; karşılığında
  model dosyası güvenilir kod olarak çalıştırılır (§7). Loader, kanonik
  `build()` dışında `create()`/`make()`, modül düzeyi `model`/`MODEL` ve
  tek `Shape` döndüren çağrıları da kabul eder, ama tek biçim budur.
- **Tek model = tek backend.** Farklı backend'li iki `Shape` boolean
  yapılamaz; `Model.add` da bunu korur. İstisna tek yönlüdür: hedef model
  `mesh` ise CAD şekli `to_mesh()` (varsayılan tolerans 0,1 mm) ile
  tessellate edilip kabul edilir — exact bilgi geri dönüşsüz kaybolur.
  Tersi (mesh → CAD) her zaman hatadır.
- **Başsız ve CPU-only:** render, matplotlib `Agg` üzerinde özel bir
  ortografik painter renderer'dır (`render._draw_panel`): büyük üçgenler
  `_subdivide` ile küçültülür, tüm parçaların üçgenleri tek global
  depth-sort ile çizilir (mplot3d `Poly3DCollection`'ın centroid-sort'u
  kutu kapağı gibi büyük düz yüzlerde yanlış üçgeni üste çıkarıyordu).
  Gölgelendirme yüz normaline dayalı basit bir Lambert hesabıdır
  (`render._triangle_colors`). Açı, `VIEWS` sözlüğündeki 8 isimli
  görünümden veya `--az/--el` ile seçilir.

## 6. Genişletme noktaları

### 6.1 Yeni backend eklemek

Kayıt defteri/plugin keşfi yoktur; seçim kodun üç yerinde sabitlenmiştir.
Yeni backend için sırasıyla:

1. `src/kynix3d/backend_<ad>.py` oluştur: bir sınıf yazın.
   - Sınıf öznitelikleri: `name` (benzersiz dizgi), `supports_step`,
     `supports_fillet`.
   - §2.2'deki sözleşmenin **tamamını** aynı imzalarla uygulayın:
     `box/cylinder/sphere/cone/torus/extrude_polygon` (orijin-merkezli,
     silindir/koni +Z; `sections`'ı konumla alın), `translate`, `rotate`,
     `union/cut/intersect`, `fillet/chamfer`, `tessellate`, `volume`,
     `area`, `bbox` ve destekliyorsa `export_step(objects, path)`.
     Desteklenmeyen yetenek `AttributeError` değil `KynixError`
     fırlatmalıdır (mesh backend'deki `fillet` kalıbı).
   - `tessellate(obj, tolerance)`, `(vertices, faces)` döndürmelidir;
     toleransı yoksayıyorsanız bile imzayı koruyun.
2. `backends.py`'i bağlayın:
   - `requested_backend()` içindeki izinli küme
     `{"auto", "build123d", "mesh"}` yeni adı içerecek biçimde genişletin.
   - `get_backend()`'e lazy-içe-aktarım dalı ekleyin (`_cache` düzenini
     koruyun); `auto`'nun tercih sırasını değiştirecekseniz indirme
     probunu `_build123d_available()` kalıbıyla ekleyin.
3. `cli.py`'deki ortak `--backend` seçimini
   `choices=("auto", "build123d", "mesh")` yeni adla genişletin.
4. `Model.add`'deki tek-yönlü dönüşümün yalnızca `name == "mesh"` için
   çalıştığını unutmayın: yeni backend mesh-benzeri tessellated temsil
   kullanıyorsa dönüşüm dalını genelleştirin; CAD-benzeri ise mevcut
   "geri dönüşsüz" davranışı bilinçli koruyun.
5. `doctor` çıktısındaki sabit modül listesine yeni bağımlılığınızı ekleyin
   (istenirse) ve backend paritesini test edin: her primitif için
   bbox/hacim yakınlığı, boolean sonrası watertight tessellation,
   `tessellate`'in boş dönmemesi.

### 6.2 Yeni primitif eklemek

1. **Backend'e metot:** her iki backend'e de aynı argüman sırasıyla,
   aynı yerleşim sözleşmesiyle (orijin-merkezli; silindir-benzeri ise
   merkezli ve +Z) bir metot ekleyin. build123d tarafında sürüm fallback'i
   gerekiyorsa köşe/temel tabanlı `Solid.make_*` sonuçlarını orijine
   yeniden merkezleyin (`backend_build123d._center` kalıbı); mesh
   tarafında `trimesh.creation.*` veya el yapımı `(verts, faces)`
   (bkz. `_frustum`) kullanın. Yalnızca tek backend yapabiliyorsa öteki
   aynı imzayla `KynixError` fırlatsın.
2. **Halka açık sarmalayıcı:** `shapes.py`'ye, mevcut primitiflerin
   kalıbında bir fonksiyon yazın: girdi doğrulaması, `get_backend(backend)`,
   `be.<yeni>(...)` çağrısı, `Shape(..., be)` ile sarma ve sonunda
   `_finish(shape, at, axis)` — böylece `at=`/`axis=` desteği bedavaya
   gelir. Primitif merkezi değilse (örn. `extrude_polygon` gibi) bu
   istisnayı docstring'de açıkça yazın.
3. **Dışa aktarım:** `__init__.py`'de hem `from .shapes import ...`
   satırına hem `__all__` listesine yeni fonksiyonu ekleyin.
4. **Doğrulama:** yeni primitifin ürettiği native nesnenin
   `tessellate/volume/bbox` ve boolean'lardan geçtiğini, iki backend'de de
   (ya da tek backend + ötekinde `KynixError`) test edin.

### 6.3 Yeni export biçimi / CLI komutu (kısa)

- Yeni biçim: `export.py`'deki `_FORMATS` ve `_SUFFIX_TO_FORMAT`'a ekleyin,
  `_export_shapes`'e dal yazın; CAD'e özgüyse biçim kontrolünü
  `supports_step` benzeri bir yetenek bayrağıyla gate'leyin. Ayrıca
  `cli.py`'deki iki ayrı `--format` seçimi (`build` ve `export`
  komutları) da sabit listeler içerir — ikisini de genişletin.
- Yeni komut: `build_parser()`'a bir alt ayrıştırıcı + `set_defaults(func=...)`
  ve `cli.py`'ye `cmd_*` fonksiyonu eklemek yeterlidir; ortak bayraklar
  (`--backend`, `--tolerance`, `--verbose`) `common` üst ayrıştırıcısından
  miras alınır.

## 7. Bilinen sınırlamalar ve nedenleri

Aşağıdakiler v0.1.0 kodundan okunan davranışlardır; "neden" sütunu,
kısıtın tasarımdan mı yoksa uygulamanın mevcut biçiminden mi kaynaklandığını
gösterir.

- **Fillet/chamfer yalnızca build123d'de ve tüm kenarlarda.** Mesh
  backend bilinçli olarak reddeder; build123d tarafı da kenar seçemez:
  `Shape.fillet(radius)` backend'e yalnızca yarıçap geçer, backend tüm
  kenarları alır (`_edges()`). Kenar seçimi v0.1 API'sinde yoktur; bu
  yüzden yarıçap en ince komşu duvara sığmalı, delik ağızlarının da
  yuvarlanacağı ve işlemin erken/sık başarısız olabileceği bilinmelidir.
- **STEP yalnızca build123d'de ve parça adları korunmaz.** Mesh temsili
  tessellated olduğu için exact B-rep geri kazanılamaz; export katmanı
  bunu `supports_step` ile erken ve açıkça reddeder. Çok parçalı STEP,
  adsız bir `Compound` olarak yazılır (`export_step` çocuk listesini
  verir); isimli montaj yapısı v0.1'de yoktur. GLB'de adlar korunur
  (isimlendirilmiş `trimesh.Scene`).
- **Mesh geometrisi inşa anında sabitlenir; `--tolerance` mesh'i
  inceltmez.** Silindir/koni `segments` (varsayılan 64) ile, küre sabit
  ico-sphere alt-bölmesiyle (3), torus sabit 48x24 segmentle üretilir;
  `MeshBackend.tessellate` toleransı yoksayar. build123d'de tersi geçerli:
  exact gövde üretilir, `sections` yoksayılır, inceliği tolerans belirler.
  Sonuç: aynı model iki backend'de farklı hacim/faset sayısı verebilir.
- **Doğrulama tessellation üzerinden yapılır.** Watertightlik, winding ve
  yüz sayısı, native CAD topolojisine değil üretilen trimesh ağına
  bakılarak raporlanır. Hacim ise native backend'den gelir — rapor iki
  kaynağı karıştırır. Örtüşme kontrolü ayrıca *best-effort*'tur: yalnızca
  iki taraf da watertight ise çalışır, manifold kesişimi istisna verirse
  sessizce atlanır, eşik küçük parçanın %5'idir. Nedeni: kontrol, üçüncü
  bir geometri motoruna (manifold kesişimi) dayalı bir sezgiseldir.
- **Boolean sağlamlığı tamamen backend'e emanettir.** `validate` yalnızca
  sonucu gözler. Yüz-yüze tam hizalı/teğet kesiciler ve yalnızca temas
  eden birleşimler, backend'lerde kırılgan ya da watertight olmayan
  sonuçlar üretebilir; tasarım kuralı kodda değil model disiplinindedir
  (kesiciyi taşıracağınız yüzlerin ötesine uzatmak gibi).
- **Transform'lar orijin merkezlidir; yerleşim bir istisna taşır.**
  `rotate()` şeklin merkezinde değil dünya orijininde döndürür.
  `extrude_polygon` ise tek merkezsiz primitifdir (z: 0..h, mutlak XY
  noktalar). Ayrıca `shapes._finish` keyfi eksenleri `asin` tabanlı
  açıyla eşler: tam −Z özel durumu dışında +Z'den 90°'den büyük açılı
  yönler yanlış eşlenebilir — pratikte eksen olarak X/Y/Z ya da küçük
  açılar kullanın, keyfi yön gerekiyorsa sonucu render ile doğrulayın.
- **Render'daki clip gerçek bir kesit değildir.** `--clip`, üçgenlerin
  *merkez noktasına* bakarak bütün yüzleri atar/tutar
  (`render._clipped_mesh`); kesme düzlemini kesen üçgenler de bütün
  düşer. Yalnızca önizlemedir, modele/export'a etkisi yoktur. Renklendirme
  de gerçek bir rasterizer değil, normal-ışık çarpımıdır.
- **Model dosyası sandbox değildir.** `loader` modeli `exec_module` ile
  süreç içinde çalıştırır; kardeş içe aktarımlar için dizin `sys.path`'e
  geçici eklenir. Bu, "kod olarak model" kararının bedelidir: yalnızca
  güvendiğiniz `model.py` dosyalarını çalıştırın.
- **Karma backend'ler yasak, dönüşüm tek yönlüdür.** `Model.add` yalnızca
  hedefi `mesh` ise CAD şeklini 0,1 mm varsayılan toleransla mesh'e
  çevirir; tersi hata verir. Eski build123d sürümlerinde `torus` primitif
  bulunmayabilir (hata, mesh backend'e yönlendirir):
  `backend_build123d` sürümler arası API farklarını deneme/geri düşme
  zincirleriyle taşır, bu yüzden davranış build123d sürümüne bağımlıdır.
- **Sabit listeler genişletmeyi dağıtır.** Backend adları
  `backends.requested_backend` ve CLI `--backend` seçimlerinde, export
  biçimleri `export._FORMATS` ve iki CLI `--format` listesinde tekrar
  sabittir; yeni backend/biçim için buraların hepsi güncellenmelidir
  (§6). Aynı şekilde `doctor` çekirdek sağlık kontrolünü yalnızca
  `trimesh`/`matplotlib` üzerinden yapar: `manifold3d` ya da `shapely`
  eksikse bunu basar ama mesh boolean/extrude işlemleri ancak
  kullanıldıklarında hata verir.
- **Per-part export'ta biçim çözümlemesinin tuhaflığı (v0.1.0 davranışı).**
  `--per-part` iken `export_model`, uzantıyı çıktı dizininden değil dahili
  bir sahte yoldan (`part.stl`) çözer: `--format` verilmezse varsayılan
  biçimi STL'dir; `--format stl` dışındakiler bu sahte uzantıyla çeliştiği
  için yanıltıcı bir "extension does not match" hatası verir. v0.1'de
  per-part kullanımında pratik yol STL'dir.

Özetle v0.1 mimarisi bilinçli bir takas üzerine kuruludur: **aynı model
dosyası** her yerde çalışır, ancak exactlik (STEP, fillet, analitik
yüzeyler) yalnızca OpenCascade'in kurulabildiği yerlerde vardır; hafif
ortamlarda mesh backend aynı dosyayı "yeterince doğru" bir tessellated
temsil ile yaşatır. Sınırlar, §6'daki genişletme noktalarından büyütülebilir
ama v0.1 için yukarıdaki liste kodun gerçek davranışıdır.

