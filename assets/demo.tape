# Charmbracelet VHS tape for recording the packtra README demo GIF.
# Install VHS: brew install vhs
# Run:         vhs assets/demo.tape

Output assets/demo.gif

Set Shell "zsh"
Set FontSize 14
Set Width 1200
Set Height 680
Set Padding 18
Set Theme "Catppuccin Mocha"
Set TypingSpeed 55ms

Hide
Type 'export PATH="$PWD/target/release:$PATH"'
Enter
Type "clear"
Enter
Sleep 400ms
Show

Type "packtra --demo"
Enter
Sleep 2.4s

# Navigate through active processes
Down
Sleep 700ms
Down
Sleep 700ms

# Toggle system/background processes off and back on
Type "s"
Sleep 1.4s
Type "s"
Sleep 1.1s

# Sort by TX/s, then back to RX/s
Type "2"
Sleep 1.3s
Type "1"
Sleep 1s

# Switch units between Bytes/s and bits/s
Type "u"
Sleep 1.3s
Type "u"
Sleep 900ms

# Live search filter
Type "/"
Sleep 400ms
Type "chrome"
Sleep 1.4s
Escape
Sleep 800ms

# Open help modal briefly
Type "?"
Sleep 1.5s
Escape
Sleep 600ms

# Quit cleanly
Type "q"
Sleep 400ms
