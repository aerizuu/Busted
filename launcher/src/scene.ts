// The backdrop behind the header and Play: a steel-dark wall, a chain across it,
// a faint patrol-light wash and the Busted B standing on the right.
function chain(): string {
  const links: string[] = []
  const count = 15
  for (let n = 0; n < count; n++) {
    const x = 40 + n * 46
    const y = 60 + n * 19
    const turn = n % 2 ? 90 : 0
    // Alternate flat and edge-on links, as a real chain hangs.
    links.push(n % 2
      ? `<rect x="-5" y="-15" width="10" height="30" rx="5" transform="translate(${x} ${y}) rotate(22)"/>`
      : `<rect x="-11" y="-17" width="22" height="34" rx="11" transform="translate(${x} ${y}) rotate(${22 + turn})"/>`)
  }
  return links.join('')
}

function wall(): string {
  return `<svg class="scene-busted" viewBox="0 0 1040 470" preserveAspectRatio="xMaxYMid slice">
    <defs>
      <linearGradient id="steel" x1="0" y1="0" x2="1" y2="1">
        <stop offset="0" stop-color="#f4f4f4"/><stop offset=".45" stop-color="#7c7c7c"/><stop offset="1" stop-color="#1b1b1b"/>
      </linearGradient>
      <radialGradient id="patrol-blue" cx="0" cy="0" r="1"><stop offset="0" stop-color="#4f7dff" stop-opacity=".22"/><stop offset="1" stop-color="#4f7dff" stop-opacity="0"/></radialGradient>
      <radialGradient id="patrol-red" cx="1" cy="0" r="1"><stop offset="0" stop-color="#ff3b4d" stop-opacity=".2"/><stop offset="1" stop-color="#ff3b4d" stop-opacity="0"/></radialGradient>
      <linearGradient id="b-fade" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stop-color="#fff" stop-opacity="0"/><stop offset=".28" stop-color="#fff"/></linearGradient>
      <mask id="b-mask" maskUnits="userSpaceOnUse" x="0" y="0" width="1040" height="470"><rect width="1040" height="470" fill="url(#b-fade)"/></mask>
    </defs>
    <ellipse class="patrol" cx="120" cy="-40" rx="420" ry="260" fill="url(#patrol-blue)"/>
    <ellipse class="patrol" cx="960" cy="-40" rx="420" ry="260" fill="url(#patrol-red)"/>
    <g class="chain" fill="none" stroke="url(#steel)" stroke-width="5" opacity=".34">${chain()}</g>
    <g mask="url(#b-mask)"><image class="b-big" href="/brand/b-mark.png" x="560" y="-46" width="560" height="560"/></g>
  </svg>`
}

export function scene(): string {
  return `<div class="scene" aria-hidden="true">${wall()}</div>`
}
