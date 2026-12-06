# Payment-card fields: never type, never read

Date: 2026-12-06.

## Question

How can compuse recognise payment-card fields (number, security code, expiry) on the web, Windows and macOS, so it never types into them or reads them? Today only password fields are protected.

## Sources

- **[HTML]** WHATWG. *HTML Living Standard*, §4.10.18.7 "Autofill", read 2026-12-06. https://html.spec.whatwg.org/multipage/form-control-infrastructure.html
  - The autofill field names include `cc-number` ("Code identifying the payment instrument (e.g. the credit card number)"), `cc-exp`, `cc-exp-month`, `cc-exp-year` and `cc-csc` ("Security code for the payment instrument (also known as the card security code (CSC), card validation code (CVC), card verification value (CVV)…").
  - The `autocomplete` attribute is a list of tokens. A section name, and "shipping" or "billing", can come before the field name, for example `billing cc-number`.
  - `cc-name` (the name on the card) is in the same table, but it is not a secret.
- **[UIA]** Microsoft. *Automation Element Property Identifiers*, Win32 documentation, read 2026-12-06. https://learn.microsoft.com/en-us/windows/win32/winauto/uiauto-automation-element-propids
  - `UIA_IsPasswordPropertyId` "indicates whether the automation element contains protected content or a password. When the IsPassword property is TRUE and the element has the keyboard focus, a client application should disable keyboard echoing".
  - The page defines no property for payment cards. A search of the page for "card" and "credit" finds nothing.
- **macOS AX.** Only the secure text field subrole (`AXSecureTextField`) is handled, in `compuse-macos/src/mapping.rs`. Nothing for card fields was found. The Apple documentation page could not be read as text: it renders with JavaScript. So "macOS has no card attribute" is **unverified**.

## What we adopt

1. **Web.** The browser backend reads the `autocomplete` tokens of every editable node, in the same call that checks for `type=password`.
   - A token starting with `cc-number`, `cc-csc` or `cc-exp` marks the element as a card field. The backend never reads its value.
   - `SET_VALUE` refuses such a field inside the page as well, as it already does for passwords.
2. **Every platform.** The agent classifies an element as a card field from its label or automation id, using these words:
   - card number, cvc, cvv, csc, security code, expiry date, expiration date, mm/yy, and the `cc-…` tokens.

   Native platforms have no semantic flag for this, so labels are the only signal. The cue list is ours.
3. **Card fields are treated as sealed.**
   - Their value is dropped before the model sees anything.
   - `set_value` on them is refused, with feedback telling the model to ask the user to type the details.
   - The observer drops their lines.
4. **Keystrokes into a focused sealed field are refused (password or card).** Letter and digit chords with no command modifier are rejected while such a field has focus. Before this, a planner could focus a password field and type into it one key at a time. This is the client-side counterpart of the UIA guidance on keyboard echo.

## Rejected

- **Leave payment cards to the confirmation step.** Confirmation covers the *pay* action. It does not stop card data from being read into the model's context, or typed by the agent.
- **Detect card numbers by value (a Luhn check).** That needs reading the value first, which is exactly what we must not do.
- **Classify on the native backends only.** That would mean three copies of the rule. Classifying in the agent covers all backends at once.

## Open

- Card fields inside cross-origin payment iframes (hosted card fields) are only as visible as the browser backend's frame handling. Untested.
- The label cues are English only.
- `one-time-code` is a password-type autofill field in [HTML]. It is not treated as sealed yet.
