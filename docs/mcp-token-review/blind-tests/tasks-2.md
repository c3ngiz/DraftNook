# Open document (page p0 is shown)
Screen 1 "Alto • Journey details" (frame at 0,0). Frame 104 "Btn" (a row layout) holds text 105 "Button". Frame 106 "Actions" is an empty row layout.
Frame 107 "Next" is another screen on the page. Frame 108 "Card" holds texts 109 to 119 ("Stop 1" to "Stop 11"), directly on the page.

# Tasks (in this order; use as few calls as sensible; one call may cover several tasks)
C1 In screen 1, every text with font size 14 becomes font size 15. You do not know the ids.
C2 Build a dashboard panel "Sales" at x=3000, y=0, 800 x 500, white, radius 16: the title "Sales" at the top, below it a row of three equally wide cards (Revenue 48.2k, Orders 1,204, Refunds 12; each card shows its label and its value), and below the cards a line chart of the values 3, 8, 5, 12, 9, 14.
C3 Put this icon into 104, in front of its text, and set the gap of 104 to 8: <svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><path d="M8 1v14M1 8h14" stroke="#ffffff" stroke-width="2"/></svg>
C4 Create a text style "Body" (Inter, 16, weight 500, line height 24) and use it for the texts 109, 110 and 111.
C5 Create a second page "Archive" and move the frame 107 onto it.
C6 Create a frame "Sheet", 320 x 200, white, at x=3000, y=700, with the centred text "Saved". A click on 104 opens it as an overlay at the bottom of the screen with a 200 ms dissolve. Pressing Escape on Sheet closes the overlay.
C7 Copy 108 to 400 further right. In the copy, the first text becomes "New stop" and the last text is deleted.
C8 Create a number variable space/actions = 12 in the collection Space and bind the gap of 106 to it.
C9 Give 108 a dashed (4, 2) outside border, 2 thick, in #FF562C, and set its opacity to 90 %.
C10 Fill 106 red (#FF0000), then take exactly that step back with undo.
Finally look at a picture of the panel "Sales" once.
