# Help topics

The reply to `help TOPIC` in the tool `look`.

## components

```text
component 104 : description (104 keeps its ID)
 prop 105 text Label (105 is a layer in it, kind text|visible|component; several layers may share a name; needed before instances use it)
variants : Toggle
 12 State=On
 13 State=Off
turns the layers 12 and 13 into the variants of one set
instance COMPONENT x,y PROPS NAME=value (also picks a variant: State=On). Indent "LAYER PROPS : text" below it to change layers inside.
50 NAME=value changes an existing instance. Quote a NAME with spaces: "Show icon"=true
```

## variables

```text
vars Theme Light,Dark (without modes: one mode, or those it has)
 bg #FFF|#000
 space/card 16|12
(one value per mode; #hex, number, true/false, text, or $other as alias)
Creates or changes. Use as $bg for any color, or key=$name for width height gap padding radius stroke_width opacity font_size text visible, padding_top.., top_left_radius..; key=none unbinds.
mode=COLLECTION:MODE is a prop of frames, instances and pages (COLLECTION:none resets)
textstyle 16/600 font=Inter line_height=24 -1% : name (creates or changes; use as text_style=name)
rename $old : new (or v3, s4)
```

## prototype

```text
on LAYER TRIGGER ACTION [KIND from=SIDE 300ms easing=E] [then ACTION ...]
All "on" lines of a layer in one script replace its old ones; on LAYER none clears.
TRIGGER click drag hover press mouse_enter mouse_leave key=Escape delay=800
ACTION navigate ID, scroll_to ID, swap_overlay ID, change_to VARIANT_ID, open_overlay ID place=center|top|bottom|left|right|below dims=false closes_outside=false, back, close_overlay, open_link URL, set_variable $name "count + 1", set_mode COLLECTION:MODE
KIND instant dissolve move push slide smart; from= the side the new screen comes from; E linear in out in_out curve(a,b,c,d) spring(0..1)
flow SCREEN : name marks a start; without a name it is removed
```

## more

```text
page [index=0] [#hex] : name creates; p2 [index=0] [#hex] [mode=C:M] [: name] changes
chart line|area|bars x,y,w,h #hex values=3,5,8 [min=0] [max=9] [smooth] [in=ID] [index=0] : name (no axes; x,y,w,h or w=fill h=200 in a layout)
svg x,y name=N [in=ID] [index=0] <svg ...> (markup on one line)
image "/abs/path.png" x,y,w,h [in=ID] [index=0] : name (or data=BASE64)
Grid: layout=grid columns=1fr,200,hug rows=.. row_gap; child cell=col,row,colspan,rowspan from 0
In a layout: absolute keeps x,y; pin_x pin_y=start|end|both|center|scale when a parent without layout resizes
scroll=none|vertical|horizontal|both; child when_scrolled=moves|fixed|sticks
mask=none|alpha|outline|brightness blend=multiply.. points=5 (star, polygon) stroke_dashes=4,2 stroke=#hex,t,r,b,l per side
inner_shadow=x,y,blur,spread,#hex blur=8 backdrop_blur=8 (several: join with ;)
list=none|bullets|numbers paragraph_spacing text_case=original|upper|lower|title tabular_numbers underline italic locked
```
