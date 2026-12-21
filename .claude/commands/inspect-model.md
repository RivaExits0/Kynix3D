---
description: "Mevcut Kynix3D modeli için contact sheet + parça bazlı renderlar (--only/--highlight/--clip) alıp görsel inceleme raporu üretir"
argument-hint: "[model.py yolu] [odak parça veya soru, örn. kapağın oturuşu]"
allowed-tools:
  - Bash(kynix3d *)
  - Read
  - Glob
---

Kullanıcı isteği / odak: $ARGUMENTS

Model yolu (örn. `model.py` veya `examples/box_with_lid/model.py`) ve varsa odak parça/soru bu metinden çıkar. Argüman metninde ($ARGUMENTS) yol belirtilmemişse kökteki `model.py`'yi varsay; o da yoksa `Glob` ile bul ve kullanıcıya sor. Amacın kodu değiştirmek değil, görsel kanıta dayalı bir inceleme raporu üretmek. Parça adlarını uydurma: önce envanterden al.

## 1) Sayısal envanter

```sh
kynix3d model info <model.py> --json
```

- `parts[]` içinden her parçanın `name`, `size_mm`, `volume_mm3`, `faces`, `watertight` değerlerini ve genel `size_mm`/`volume_mm3` özetini al.
- Ortam hatası alırsan `kynix3d model doctor` çalıştır.
- Not: `info`, validate değildir (sorun listesi vermez); watertight hükmünü buradaki alandan oku, kesin doğrulama için istersen `kynix3d model validate <model.py> --strict --json` da koşabilirsin ama odağın görsel inceleme.

## 2) Contact sheet al ve incele

```sh
kynix3d model views <model.py> -o sheet.png
kynix3d model render <model.py> -o preview.png
```

- `views`: `-o` zorunludur, `--size` varsayılanı `1500x1100`. 3x3 sheet: iso/front/top/right/back/left + wireframe + `clip z<=orta` kesiti + bbox'lu iso.
- `render`: tek PNG, `--view` varsayılanı `iso` (seçenekler: `front|back|right|left|top|bottom|iso|iso_back`).
- Üretilen her PNG'yi `Read` ile aç; sheet'i panel panel değerlendir.

## 3) Parça bazlı renderlar

Odak parçalar ve şüpheli bölgeler için (parça adları envanterden):

```sh
# Tek parça
kynix3d model render <model.py> -o body_only.png --only body
# Birden çok parça (tekrarlanabilir veya virgüllü)
kynix3d model render <model.py> -o lid_knob.png --only lid --only knob
kynix3d model render <model.py> -o lid_knob.png --only lid,knob
# Bir parçayı gizleyip altındakini görmek
kynix3d model render <model.py> -o no_lid.png --hide lid
# Vurgulama (renk # içeriyorsa tırnakla)
kynix3d model render <model.py> -o highlighted.png --highlight lid
kynix3d model render <model.py> -o highlighted.png --highlight 'lid:#E45756'
# Yakın plan: --focus ile --zoom veya --distance (ikisi birlikte verilmez)
kynix3d model render <model.py> -o lid_close.png --focus lid --zoom 2
```

- `--only/--hide/--highlight` bayrakları `views` komutunda da geçerlidir; `--clip`, `--focus`, `--zoom`, `--view` yalnızca `render`'dadır. Bilinmeyen parça adı hata verir — envantere dön.
- views sheet'inde genel görünümü, parça renderlarında tekil şekil/konumu doğrula.

## 4) Özel açılar ve kesitler

```sh
kynix3d model render <model.py> -o front.png --view front --bbox
kynix3d model render <model.py> -o angle.png --az 45 --el 20 --size 1200x900
kynix3d model render <model.py> -o wire.png --wireframe
kynix3d model render <model.py> -o section.png --clip z<12
kynix3d model render <model.py> -o section_x.png --clip x>=0
```

- `--clip` sözdizimi: `--clip z<12`, `--clip x>=0` gibi; koordinatlar merkezli model uzayındandır (parça merkezleri `at=` ile verilmişti). İç boşluk, duvar kalınlığı ve iç içe geçmeleri kesitle kontrol et.
- `--az/--el` derece cinsinden kamera açısıdır ve `--view`'ı ezer.
- `--size WIDTHxHEIGHT` (örn. `900x675`, en küçük `50x50`).

## 5) Görsel raporu yaz

- **Genel:** model adı, genel boyut (mm), parça sayısı; envanterden özet.
- **Parçalar:** tablo — ad, boyut, hacim, watertight (info verisi).
- **Görsel bulgular:** sheet panellerine ve parça renderlarına atıfla; her parçanın konumu, yönü, komşusuyla ilişkisi. Hangi PNG'de ne gördüğünü açıkça söyle.
- **Şüpheli sorunlar:** öncelik sırasıyla — örtüşme, havada asılı parça, yanlış yönde açılan boşluk, ince duvar, asimetri, kayıp parça. "Görselde görüldü" ile "sayısal veriden çıkarıldı"yı ayır.
- **Önerilen düzeltmeler:** tam parça adı ve ilgili parametreyle (örn. `lid` parçasının `at=` z değeri), ama kodu değiştirme. Düzeltme istenirse bunu `/build-model` komutuna yönlendir.
