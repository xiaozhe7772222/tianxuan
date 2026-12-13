# TianXuan launcher mark

[tianxuan-launcher.png](tianxuan-launcher.png) is the 512 px README preview.
Its rounded-square mask is only for display here; the Android launcher supplies
its own mask.

The Android sources are the [adaptive icon](../../app/src/main/res/mipmap-anydpi-v26/tianxuan_launcher.xml)
and its [themed variant](../../app/src/main/res/mipmap-anydpi-v33/tianxuan_launcher.xml).
The moon and seven stars stay inside the 66 dp safe circle on a 108 dp canvas.
For a static preview, composite the [background](../../app/src/main/res/drawable/tianxuan_launcher_background.xml)
and [foreground](../../app/src/main/res/drawable/tianxuan_launcher_foreground.xml)
and crop 18 dp on each edge before applying a mask. Keep the
[monochrome layer](../../app/src/main/res/drawable/tianxuan_launcher_monochrome.xml)
transparent outside the mark for launcher tinting.

Other images in this folder are historical artwork, not Android launcher resources.
