# Doichi3D ve ajan odaklı açık kaynak 3D modelleme araçları

Doichi3D'nin kendi fikrinde iki proje şu an önde: **Sculta** ve **claykit**. İkisi de ajanlar için tasarlanmış küçük ve hızlı araçlar. B-Rep CAD tarafında **vcad**, **SolidCraft** ve **SimpleCADAPI** Doichi3D'den bir adım ileride. Doichi3D'nin diğerlerinde olmayan yanı tarayıcı içindeki interaktif koyu temalı viewer'ı, `scene.json` operation log'u ve son eklenen otomatik çakışma ayırma komutu.

## Doichi3D bugün ne yapıyor

Mevcut checkout'ta model `model.py` ya da `scene.json` operation log'undan geliyor. CLI komutları `create, add, subtract, union, intersect, move, rotate, scale, rename, duplicate, delete, color, list, info, screenshot, views, check, repair, export, undo, redo, history, batch, projects, serve` [1]. `check --repair` bbox ile aday çiftleri bulup gerçek mesh kesişimini kontrol ediyor ve sadece gerçekten giren parçayı `move` kaydı olarak ayırıyor. Export STL, STEP, GLB ve OBJ. STEP yalnızca build123d backend'inde çalışıyor [1]. Viewer SSE ile canlı yenilenen bir Canvas 2D ekran.

Doichi3D'de olmayanlar: MCP sunucusu, 3MF çıktısı, ölçülü teknik çizim (SVG), turntable, script içinde `assert` ile kendi kendini kontrol, deterministik çıktı garantisi, B-Rep parametrik sketch ve assembly/joint desteği.

## Farkı yaratan projeler

| Proje | Lisans / dil | Doichi3D'den iyi olan yanı | Doichi3D'de olmayan eksik | Zayıf yanı |
|---|---|---|---|---|
| Sculta [2] | GPL-3.0, Rust | 1.7 MB binary, ~15 ms açılış, 6–14 MB RAM; MCP'de 4 araç; aynı işlem WASM olarak da çalışıyor | MCP, WASM, hız, token-lean dil; yüzey/kenar seçicileri (`box \| bevel \| shell \| cut`); 3MF, SVG teknik çizim, turntable, import (GLB/OBJ/STL) | Tarayıcı viewer yok; GPL; aralık 2026'da açıldı, arayüz değişebilir; STEP gerçek analitik yüzey değil |
| claykit [3] | Apache-2.0, Rust | Tam sayı ızgarada kesin boolean; her sonucu closed/2-manifold olarak doğruluyor; script içinde `assert` (volume, genus, clearance); assembly uyarısı çakışma hacmiyle; ölçülü SVG çizim; turntable (APNG); 3MF + STEP + GLB; byte-identical deterministik çıktı; transactional eval | Assert tabanlı kontrol, clearance ölçümü, 3MF, deterministik çıktı, kenar seçicili fillet/chamfer (`vertical`, `z>60`...), shell/loft/sweep/revolve/pattern, 3D text, mesh repair/decimate | STEP'te eğrisel yüzeyler düzlemsel facet; native binary hazır değil (cargo ile derleniyor); interaktif viewer yok; facet sayısı Blender'a göre yüksek |
| vcad [4] | Rust/WASM | Parametrik sketch, B-Rep kernel, assembly joint ve ileri kinematik, ajan için simülasyon arayüzü, web + masaüstü + CLI | Gerçek parametrik modelleme, joint/kinematik | Genç proje; Python ajan ekosistemiyle entegrasyon daha az |
| SolidCraft [4] | Rust | Rust B-Rep kernel, parametrik sketch, fillet/chamfer, masaüstü + tarayıcı CAD, MCP, STEP import/export | Parametrik B-Rep, gerçek CAD arayüzü | Ağır (tarayıcı tarafı), Python'dan çağrılmıyor |
| SimpleCADAPI [4] | Python + OpenCASCADE | QL seçicilerle kararlı yüzey seçimi, JSON operation graph replay, STEP AP242, FreeCAD çevirisi, entity ID'ler | Seçici tabanlı özellik seçimi, replay edilebilir graph, AP242 | Skill odaklı; viewer sınırlı |
| Forgent3D [4] | Python + build123d | Canlı preview ve rebuild döngüsü, ölçüm, skill + MCP | Parametrik parça/assembly, canlı rebuild | Masaüstü repo bakım modunda |
| text-to-cad (earthtojake) [4] | Skill koleksiyonu | build123d ile STEP/STL/3MF/DXF/GLB, CAD inceleme ve görselleştirme, robot tanımı (URDF, SRDF, SDF) | 3MF, DXF, URDF, skill paketi | Kendi motoru yok, dış araçlara bağlı |
| CADAM [4] | Açık kaynak uygulama | Doğal dil ve görselden parametrik CAD, tarayıcı preview, STL/OpenSCAD | Görsel girdiden model, etkileşimli iyileştirme | Üretim CAD kernel'i zayıf |

Sculta rakamları projenin kendi kıyaslamasından geliyor: headless Blender'a göre 77–89 kat hızlı açılış [2]. claykit'te küçük bir bracket 68 ms'de STL oluyor, aynı iş headless Blender'da 2.6 s sürüyor [3]. Bu iki proje Python ve trimesh yükü olmadan çalıştığı için fark buradan geliyor. Doichi3D'nin mesh backend'i trimesh + manifold3d kullanıyor [1].

## Bizimle aralarındaki asıl fark

En büyük fark **hız ve dağıtım**. Sculta ve claykit tek bir küçük binary. Doichi3D Python kurulumu ve bağımlılık yüklemesi istiyor; CAD backend'i yüzlerce MB [1]. Ajan her adımda `render → bak → düzelt` döngüsünü çalıştırdığı için açılış süresi doğrudan kaliteyi etkiliyor.

İkinci fark **ajanın kendi kendini kontrol edebilmesi**. claykit script içinde `assert bracket.closed`, `assert pipe.genus == 7` yazdırıyor; başarısız olursa iki değeri ve satırı gösteriyor [3]. Doichi3D'de bu kontrol ayrı bir `check` çağrısı olarak yapılıyor ve model koduna assert yazmak için API yok. Bizim repair komutumuz da bu boşluğun bir kısmını kapatıyor.

Üçüncü fark **arayüz**. Sculta, claykit, text-to-cad ve Forgent3D MCP sunucusu veriyor; Doichi3D README'de MCP'yi roadmap'e koymuş [1] [2] [3]. Bu, ajan entegrasyonunda en somut açık.

Dördüncü fark **geometri derinliği**. Doichi3D'nin fillet/chamfer'ı tüm kenarlara uygulanıyor ve seçim yok [1]. claykit `edges="vertical"` gibi seçici kullanıyor [3]. vcad ve SolidCraft parametrik sketch ve B-Rep sunuyor [4].

Doichi3D'nin önde olduğu yerler var. Sculta ve claykit'in interaktif viewer'ı yok; Doichi3D'nin tarayıcı viewer'ı modeli canlı gösteriyor. `scene.json` operation log + `undo/redo/history` ile her komut geri alınabiliyor. `repair` komutu gerçek kesişimi ölçüp parçayı ayırıyor; claykit bunu uyarı olarak raporluyor, kendisi taşımıyor [3].

## Doichi3D'yi öne geçirecek en kısa adımlar

1. **MCP sunucusu** eklemek (eval/run, render PNG, check, repair, export). Ajan ekosistemiyle en büyük entegrasyon açığı bu.
2. **`assert` API'si**: `assert_that(m.part("a").closed)`, `clearance("a","b") > 2`, `genus("pipe") == 7`. Mevcut `validate` bu kontrolün altyapısını zaten sağlıyor.
3. **3MF export** ve **ölçülü SVG çizim** (ön/top/right). claykit'te kullanıcıların en çok işine yarayan çıktılar bunlar.
4. **Deterministik çıktı testi**: aynı sahne iki kez export edilince byte-byte aynı olsun.
5. **Seçici fillet/chamfer**: `fillet(r, edges="vertical" | "z>60")`. Bu build123d'de kenar seçimiyle mümkün.
6. **`--json` tutarlılığı ve `lint`**: temiz sahne için hiçbir şey basmayan, hata olduğunda satır ve ipucu veren bir komut.

## References

[1]: https://github.com/RivaExits0/Doichi3D "Doichi3D repository README"
[2]: https://www.opensourcealternatives.to/item/sculta "Sculta: Headless 3D modeling engine for AI agents - Open Source Alternatives"
[3]: https://github.com/OuterSpacee/claykit "OuterSpacee/claykit - GitHub"
[4]: https://github.com/mlightcad/awesome-cad-agent "mlightcad/awesome-cad-agent: curated list of CAD agents and MCP servers"
