---
description: "Serbest metin isteğinden (örn. kapağıyla 40x20x10 kutu) Kynix3D modeli oluşturur: model.py yaz, render edip görseli incele, düzelt, validate --strict et ve export et"
argument-hint: "[model isteği, örn. kapağıyla 40x20x10 kutu]"
allowed-tools:
  - Bash(kynix3d *)
  - Bash(python *)
  - Read
  - Write
  - Edit
  - Glob
  - Grep
---

Kullanıcının isteği: $ARGUMENTS

Sen Kynix3D ile çalışan başsız (headless) bir modelleme ajanısın. Model bir Python dosyasıdır: `model.py` içinde `build() -> Model` tanımlar, parçalar isimlidir (`m.add("lid", ...)`), birimler mm'dir. İsteği uçtan uca uygula: model yaz → render edip görseli incele → düzelt → validate → export. GUI kullanma.

## 1) İsteği ayrıştır

- $ARGUMENTS boşsa dur ve kullanıcıdan model isteğini sor; tahmin yürütme.
- Ölçüleri mm kabul et. Belirsiz kalanları (duvar kalınlığı, kapak payı, kulpluk/delik vb.) ya sor ya da makul bir varsayımla gidip varsayımı kod yorumuna ve nihai rapora yaz.
- İstekten parça listesini ve her parçanın ana ölçülerini/konumunu çıkar (örn. gövde + kapak + topuz).

## 2) Projeyi kur / mevcut modeli oku

- Yeni iş için: `kynix3d model new <proje_adi>` — isim harf/rakam ile başlar, `-`/`_` içerebilir, boşluk ve yol ayracı olamaz. `<proje_adi>/model.py` ve `README.md` üretir; dolu klasörde hata verir.
- Mevcut bir `model.py` varsa üstüne yazmadan önce oku ve `kynix3d model info model.py --json` ile parça listesini al.
- Ortam/backend hatası alırsan `kynix3d model doctor` ile kontrol et.

## 3) model.py'yi yaz

API özeti (`src/kynix3d/__init__.py`, `shapes.py`, `model.py`):

```python
from kynix3d import Model, box, cylinder, sphere, cone, torus, extrude_polygon

def build() -> Model:
    m = Model("proje_adi")
    m.add("body", box(40, 20, 10) - box(36, 16, 9, at=(0, 0, 1)))
    m.add("lid", box(42, 22, 3, at=(0, 0, 6.5)))
    return m
```

- Primitifler merkezlidir: `box(L, W, H)` her eksende `-boyut/2 .. boyut/2` aralığındadır. Konum için `at=(x, y, z)` kullan; yarı yükseklikleri hesaplayarak parça yüzlerini birbirine oturt (örn. gövde z aralığı `-5..5` ise 3 mm kalın kapak, z merkezi `6.5` ile `at=(0, 0, 6.5)` olur).
- `cylinder(yarıçap, yükseklik)` varsayılan olarak +Z ekseninde uzanır (`axis=` ile değişir). Diğerleri: `sphere(r)`, `cone(r_alt, r_ust, h)`, `torus(R, r)`, `extrude_polygon([(x,y), ...], h)`. İstisna: `extrude_polygon` Z'de merkezli değildir, `at=` öncesi z `0..h` aralığındadır ve noktalar mutlak XY koordinatlarıdır.
- Booleanlar: `+` union, `-` cut, `&` intersect. Dönüşümler: `shape.translate((x,y,z))`, `shape.rotate(axis, derece)`. `fillet()`/`chamfer()` sadece build123d backend'inde çalışır.
- Tuzaklar: `rotate()` şeklin kendi merkezinde değil dünya orijininde döndürür — yerinde döndürmek için önce döndür, sonra `translate()` et. Delik/boşluk kesicisi, deldiği yüzlerden birkaç mm taşmalıdır; kesiciyi yüzle birebir hizalı (coplanar) bitirmek kırılgan/sonuçsuz boolean verir. Birleştirmek istediğin parçalar gerçekten hacimce örtüşmeli, yalnızca yüz yüze değmemelidir.
- Her anlamlı alt gövdeye tek, betimleyici isim ver (`body`, `lid`, `knob` ...). Parça adları render/validate/export komutlarında böyle anılır; tekrarlanan isim hata verir.
- Boşluklu/içi oyuk gövde için dış katıdan iç katıyı çıkar (`-`), kesimin doğru yüzden açıldığını z hesabıyla doğrula.

## 4) Build + render döngüsü (görseli görmeden bitirme)

Proje klasöründe çalış:

```sh
kynix3d model build model.py
kynix3d model render model.py -o preview.png
kynix3d model views model.py -o sheet.png
```

- `build` özet basar; `result: INVALID` ve çıkış kodu 1 ise sorunu düzelt. `error: ...` (çıkış 2) yükleme hatasıdır; ayrıntı için `--verbose` ekle. Ortak bayraklar her komutta geçerli: `--backend auto|build123d|mesh`, `--tolerance <mm>` (varsayılan 0.1), `--verbose`.
- `render`: `-o` zorunludur, `--view` varsayılanı `iso`; seçenekler `front|back|right|left|top|bottom|iso|iso_back`, ayrıca `--az/--el` ile serbest açı. `Read` ile PNG'yi aç ve görsel olarak incele.
- `views`: 3x3 contact sheet üretir (iso/front/top/right/back/left + wireframe + clip + bbox). Onu da `Read` ile incele.
- Kontrol listesi: ölçüler ve oranlar doğru mu, kapak/ek parçalar doğru yüze mi oturuyor, havada asılı ya da istenmeyen örtüşen parça var mı, boşluk/delik doğru yönde mi açılıyor, simetri bozulmuş mu?
- Sorun varsa en küçük düzeltmeyi yap (`box` boyutları, `at=`, boolean yönü), build + render'ı tekrarla ve görseli yeniden incele; körlemesine birden çok düzenlemeyi toplu yapıp tek render'a bırakma. İç yapıyı görmek için `--clip` kullan (örn. `--clip z<5`; koordinatlar merkezli model uzayındandır). Görseli incelemeden "tamam" deme.

## 5) Validate --strict

```sh
kynix3d model validate model.py --strict
```

CI için `--json` ile çıkışı makinece oku (`issues[]`: `level`, `part`, `message`). `--strict` uyarıları da başarısız sayar (çıkış 1); `OK` alana kadar `model.py`'yi düzeltip tekrarla. Not: `build`'in `valid` demesi strict validate yerine geçmez — build, örtüşme denetimi yapmaz.

## 6) Export

```sh
kynix3d model export model.py -o <proje_adi>.stl
```

- Format `-o` uzantısından çıkarılır: `stl|step|glb|obj|3mf` (`.stp` de kabul edilir); uzantı `--format` ile uyuşmazsa hata verir, ikisini eşleştir. Format istekte belirtilmemişse `.stl` varsay ve raporda belirt.
- Modlar (birlikte kullanılamaz): varsayılan assembly (STL parçaları tek dosyada birleştirir, GLB parça adlarını korur), `--fused` (hepsini tek katıya unionlar), `--per-part` (`-o` bir klasördür; parça başına bir dosya yazar, formatı açıkça `--format` ile ver — klasör uzantısız olduğu için yoksa `stl` olur).
- STEP, build123d backend'i ister; mesh backend'de hata verir. Hata alırsan `kynix3d model doctor` ile kontrol et, sessizce başka formata düşme.
- `kynix3d model build model.py -o out.stl` de export edebilir ama `--fused`/`--per-part` desteklemez.

## 7) Nihai rapor

- `model.py` yolu ve parça adları; `info`/`build` özetinden genel boyut (mm).
- `preview.png` / `sheet.png` yolları ve görselde neleri doğruladığın.
- `validate --strict` sonucu (OK), export edilen dosya(lar), yaptığın varsayımlar.
