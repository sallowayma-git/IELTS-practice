// Match the host's Unicode scalar count, including for emoji.
export function validDeviceName(input) {
  const text = input.trim()
  return /[^\s\p{Default_Ignorable_Code_Point}\u2800]/u.test(text) && [...text].length <= 32 &&
    !/[\p{Cc}\u061c\u200b\u200e\u200f\u2028-\u202e\u2060\u2066-\u2069\ufeff]/u.test(text)
}

export function deviceName(state, member) {
  return state.names?.peers?.[member.id] || '—'
}
