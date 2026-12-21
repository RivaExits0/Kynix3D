# lamborghini (test model)

Low wedge supercar test model built from extruded side profiles (body and
cabin), cylinder wheels, a rear wing and embedded light bars. Original,
generic geometry made for renderer/validator stress testing — not a
branded replica.

```sh
kynix3d model render examples/lamborghini/model.py -o examples/lamborghini/preview.png
kynix3d model validate examples/lamborghini/model.py
```

Wheels, spoiler struts, taillight and headlights are deliberately embedded
a few mm into the body, so `validate` reports overlap **warnings** for
them. That is intentional: do not run `kynix3d repair` on this model
blindly — it would move attached parts apart.
