# Sword Prop — Kılıç Görsel Parçası (Display Prop)

> **Bu model yalnızca görsel/display amaçlı bir prop'tur; herhangi bir mekanizma içermez.**
> Kesici, işlevsel veya çalışır bir parça değildir — masaüstü sergileme ölçeğinde (138.5 mm) hazırlanmış, ekstrüde bir namlu profili, sığ bir fuller oluğu, bir el koruyucu, sarımlı bir kabza ve yuvarlak bir topuzdan oluşan görsel bir parçadır.

Namlu +X yönünde uzanır (izometrik görünümde düzgün görünmesi için). Parçalar birbirine değecek/çakışacak şekilde konumlandırılmıştır; birleştirme amaçlı bir mekanizma, kilit veya hareketli eklem yoktur.

![preview](preview.png)

## Ölçüler / Parametreler

Tüm birimler **mm**.

| Parametre | Değer | Açıklama |
| --- | ---: | --- |
| Toplam boy | 138.5 | Uç x = 78 ile topuz küresi sol ucu x = −60.5 arası |
| Namlu profili | (−22, ±4) → (58, ±4) → uç (78, 0) | Genişlik 8, `extrude_polygon(..., 1.2, at=(0, 0, 10.6))` (z 10.6…11.8) |
| Namlu kalınlığı | 1.2 | Ekstrüzyon kalınlığı |
| Fuller oluğu | 58 × 1.6 × 0.7 kutu kesimi | Merkez (15, 0, 11.85); üst yüze 0.3 mm derinliğinde oluk, altında 0.9 mm namlu kalır |
| El koruyucu (guard) | 6 × 26 × 7 kutu | Merkez (−25, 0, 11.2); namlu tabanına (x = −22) değiyor |
| Koruyucu topuzları | r 3 küre, 2 adet | (−25, ±13, 11.2)'de, koruyucuyla birleşik |
| Kabza çekirdeği | r 3.2 (Ø6.4) × 24 | X eksenli, merkez (−40, 0, 11.2) (x −52…−28) |
| Kabza sarımları | torus r 3.2, boru r 0.8; 5 adet | x = −30, −35, −40, −45, −49'da |
| Topuz (pommel) | r 4.5 (Ø9) küre | Merkez (−56, 0, 11.2); kabza ucuna 0.5 mm gömülü |

## Parça Listesi

| Parça adı | Ne olduğu |
| --- | --- |
| `blade` | Ekstrüde edilmiş namlu profili; üst yüzünde sığ bir fuller oluğu kesilidir |
| `guard` | Uçlarında r 3 küre topuzlar olan 6 × 26 × 7 el koruyucu |
| `grip` | X eksenli kabza çekirdeği ve üzerindeki 5 torus sarım halkası |
| `pommel` | Kabza ucundaki r 4.5 küre topuz |

## Çalıştırma

```bash
cd examples/sword_prop
doichi3d render model.py -o preview.png
doichi3d views model.py -o sheet.png
doichi3d validate model.py
doichi3d export model.py -o sword_prop.stl
```

## Kurcalanabilecek Parametreler

- **Namlu profili:** `blade_profile = [(-22, -4), (58, -4), (78, 0), (58, 4), (-22, 4)]` noktaları — namlu boyu, ucu ve genişliği buradan değişir.
- **Namlu kalınlığı / fuller:** `extrude_polygon(..., 1.2, ...)` kalınlığı ve fuller kesimi `box(58, 1.6, 0.7, at=(15, 0, 11.85))`.
- **Koruyucu:** `box(6, 26, 7, at=(-25, 0, 11.2))` boyutları ve uç küreleri `sphere(3, ...)`.
- **Kabza:** `cylinder(3.2, 24, axis="X", ...)` yarıçap/boyu; sarım halkalarının x konumları `(-30, -35, -40, -45, -49)` ve `torus(3.2, 0.8)` boyutları.
- **Topuz:** `sphere(4.5, at=(-56, 0, 11.2))` yarıçapı/konumu.

## 3D Baskı Notları

- Bu parça **yalnızca görsel/display amaçlıdır**; namlu 1.2 mm kalınlığında olup yapısal dayanım için tasarlanmamıştır, kırılgandır. Herhangi bir işlevsel kullanım düşünülmemiştir.
- Namlu düzlemi XY'dedir ve kalınlığı Z yönündedir; namluyu tabla üzerinde yatay basmak en az destekle en temiz sonucu verir.
- Kabza ve koruyucu gibi silindirik/küresel parçalar ayrı parça olarak basıldıktan sonra konumlarına yerleştirilebilir; modeldeki parçalar birbirine değme/çakışma yoluyla bir bütün görünümü verir, yapıştırma gerektirebilir.
- Boyutları büyütmek isterseniz namlu profilindeki x/y değerlerini ölçeklendirmek yeterlidir; kalınlığı (1.2 mm) artırmak baskı dayanımını görsel olarak iyileştirir.
