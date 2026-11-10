# NoteCraft string table, en-US. Message ids are stable kebab-case, grouped by area.
# Counts and names are variables; plurals use selectors. Do not build sentences from pieces.

## Self-test of the lookup code (crates/notecraft-i18n)
i18n-test-plain = Plain text
i18n-test-count = { $count ->
    [one] { $count } page
   *[other] { $count } pages
}
i18n-test-name = Open { $name } now
