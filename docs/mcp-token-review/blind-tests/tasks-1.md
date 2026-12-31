# Open document (page p0 is shown)
Screen 1 "Alto • Journey details" (frame at 0,0). Frame 104 "Btn" holds text 105 "Button". Frame 106 "Actions" is an empty row layout.
Frame 107 "Next" is another screen on the page. Frame 108 "Card" holds texts 109 to 119 ("Stop 1" to "Stop 11"), directly on the page.

# Tasks (in this order; use as few calls as sensible; one call may cover several tasks)
B1 Build a login screen at x=3000, y=0, 390 x 844, white: title "Welcome back", labels "Email" and "Password" each above a 342 x 48 input box with a grey border and radius 8, a dark full-width button "Sign in" with centred white text.
B2 Change "Zürich HB" to "Zürich Flughafen" everywhere. You do not know the ids.
B3 Make texts 109, 110, 111 green (#107758) and texts 112, 113, 114 size 18, weight 700.
B4 Make 104 a component with a text property "Label" driven by 105. Add three instances to 106 with the labels Save, Cancel, Delete.
B5 Create colour variables bg (#F4F6F7 light, #0B1520 dark) and ink (#132E45 light, #FFFFFF dark) with modes Light and Dark in the collection Theme. Use bg as the fill of 1 and ink as the fill of 105. Then copy screen 1 to 1300 further right and show the copy in Dark.
B6 A click on 109 slides to screen 107 from the right in 300 ms. Pressing Escape on 107 goes back. Screen 1 is the prototype start "Main".
B7 Give 108 a linear gradient fill from #FFFFFF to #E8F3EE, top to bottom, and a soft drop shadow (0, 8, blur 24, #00000022).
B8 Bind the corner radius of 108 to a new number variable radius/card = 16 in the collection Size.
B9 Move text 119 to the very beginning of 108, then delete text 118.
B10 Build a toggle at x=3000, y=1000: a component set "Toggle" with the variants State=Off and State=On, each a 52 x 32 rounded track with a 24 x 24 white knob (left when off, right when on; the track is green when on). A click on the Off variant changes it to the On variant.
Finally look at a picture of the login screen once.
