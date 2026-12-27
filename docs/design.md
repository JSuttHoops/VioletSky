# VioletSky on a phone

Use Bluesky for the navigation model and Apple’s compact, high-contrast type hierarchy for the presentation. Opening the app leads straight to sign-in or the timeline. People, conversations and their photos get the space.

| Decision | Reference | Application |
| --- | --- | --- |
| One continuous timeline | [Posts](https://refero.design/screens/483be15b-9548-44d3-bf28-7a2a2754e8ef) | Give avatars a fixed column. Names, handles and time share a baseline. Separate rows with a single pixel. |
| Thread hierarchy | [Threads](https://refero.design/screens/32002fb7-c792-4b61-b39e-291ea84a38d5) | Give the selected post the full width. Keep parents and replies compact. |
| Sign in | [Instagram](https://refero.design/flows/2834) and [On](https://refero.design/flows/9610) | One primary action. Keep the form visible above the keyboard and take a signed-in user straight to the feed. |
| Write | [X](https://refero.design/flows/2916) and [XChat](https://refero.design/screens/57eebd97-82db-441a-b1f4-6a8a7a937dda) | Show reply context next to the editor. Put the send control within reach. |
| Brand and motion | Apple, Tapbots and Nothing via Refero | Use Inter, a graphite canvas and violet actions. Reserve animated dots for the butterfly. Use the actual post’s media with a stable aspect ratio. |

At 720 × 1600, use roughly 30 px for body text, 26 px for supporting text and at least 80 px for a primary tap target. The dark palette starts at #111218 with #F5F4FB type and #B499FF actions. Use pink for a like and mint for a repost. Keep corners on media and raised sheets. Posts sit directly on the canvas.

Aim for 120 ms of press feedback, about 200 ms to move a selection and 260 ms to slide in a detail view. Allow another gesture to interrupt a transition. Reduced motion must preserve selection, loading, success and error states.
