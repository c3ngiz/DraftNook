# Open document
A travel app. The page shows the screen "Alto • Journey details", next to it the button "Btn", an empty row "Actions", an empty screen "Next", and a card "Card" with a list of stops.

# Tasks (in this order; use as few calls as sensible; one call may cover several tasks)
D1 Build a phone screen "Weather" at x=3000, y=0, 390 x 844, background #F4F6F7: the title "Zürich" (28, bold) and "Mostly sunny" (16, #52647A) below it, then a large "21°" (64). Below that a white card with radius 16 and a forecast of five rows: Mon 21° 12°, Tue 19° 11°, Wed 17° 10°, Thu 22° 13°, Fri 24° 14° (the day at the left, the high and the low at the right, a thin grey line between the rows). Below the card a row of three equally wide white tiles with radius 12: Wind 12 km/h, Rain 10 %, UV 4 (small label above, value below).
D2 On the journey screen, the train is late in Lugano: the time there becomes 10:41 and red (#C00000).
D3 The dark "Show ticket" button on the journey screen becomes blue (#1D4ED8) with a corner radius of 27.
D4 A click on "Btn" opens the Weather screen with a push from the right in 300 ms. Escape on the Weather screen goes back.
D5 On the journey screen, everything in #FF562C becomes #E11D48.
D6 Make the Wind tile a component with the text properties "Label" and "Value", and replace the other two tiles by instances of it, with their own texts.
D7 In "Card", remove "Stop 10" and "Stop 11", and make the first three stops bold (700).
D8 Rename the empty screen "Next" to "Checkout" and give it a column layout with gap 12 and padding 24.
D9 Create a page "Drafts" and put a copy of "Checkout" on it.
D10 Which texts on the Weather screen have too little contrast? Make them dark enough (at least 4.5).
Finally look at a picture of the Weather screen once.
