(() => {
  'use strict';

  const EXAMPLES = {
    ownership: {
      srTitle: 'ownership.sr',
      rsTitle: 'ownership.rs (Lowered)',
      guarantee: 'INVARIANTS: Borrow checking & mutability enforced unchanged by rustc · 0 silent clones',
      sr: `import std.collections: HashMap

function append_greeting(message: borrow mutable String):
    message.push_str(" world")

public function main():
    let mutable users = HashMap[borrow str, Int32]()
    users.insert("v1.0.0", 2026)

    let mutable text = String.from("hello")
    append_greeting(borrow mutable text)
    print("{} · {}", text, users.len())`,
      rs: `use std::collections::HashMap;

fn append_greeting(message: &mut String) {
    message.push_str(" world");
}

pub fn main() {
    let mut users = HashMap::<&str, i32>::new();
    users.insert("v1.0.0", 2026);

    let mut text = String::from("hello");
    append_greeting(&mut text);
    println!("{} · {}", text, users.len());
}`
    },
    traits: {
      srTitle: 'traits_and_dyn.sr',
      rsTitle: 'traits_and_dyn.rs (Lowered)',
      guarantee: 'INVARIANTS: Static & dynamic dispatch preserve exact Rust monomorphization and vtables',
      sr: `trait Summarizer:
    type Output
    function summarize(borrow self) -> Self.Output

struct Packet:
    bytes: UInt32

implement Summarizer for Packet:
    type Output = UInt32
    function summarize(borrow self) -> UInt32:
        return self.bytes

function report(item: borrow dynamic Summarizer[Output = UInt32]):
    print("bytes={}", item.summarize())`,
      rs: `trait Summarizer {
    type Output;
    fn summarize(&self) -> Self::Output;
}

struct Packet {
    bytes: u32,
}

impl Summarizer for Packet {
    type Output = u32;
    fn summarize(&self) -> u32 {
        self.bytes
    }
}

fn report(item: &dyn Summarizer<Output = u32>) {
    println!("bytes={}", item.summarize());
}`
    },
    closures: {
      srTitle: 'closures_const.sr',
      rsTitle: 'closures_const.rs (Lowered)',
      guarantee: 'INVARIANTS: Stack array [T; N] never heap-allocated; move closures preserve ownership rules',
      sr: `@derive(Debug, PartialEq)
struct RingBuf[const N: USize]:
    slots: [Int32; N]

public function main():
    let offset = 10
    let nums = [1, 2, 3, 4]
    let total: Int32 = nums.iter()
        .map(move lambda(x) => x * 2 + offset)
        .sum()
    print("total={}", total)`,
      rs: `#[derive(Debug, PartialEq)]
struct RingBuf<const N: usize> {
    slots: [i32; N],
}

pub fn main() {
    let offset = 10;
    let nums = [1, 2, 3, 4];
    let total: i32 = nums.iter()
        .map(move |x| x * 2 + offset)
        .sum();
    println!("total={}", total);
}`
    },
    async: {
      srTitle: 'concurrency_async.sr',
      rsTitle: 'concurrency_async.rs (Lowered)',
      guarantee: 'INVARIANTS: Send/Sync verified by rustc; identical thread synchronization & Future state machines',
      sr: `import std.sync: Arc, Mutex
import std.thread

async function compute_checksum(val: UInt32) -> UInt32:
    return val * 2 + 1

public function spawn_worker(counter: Arc[Mutex[UInt32]]):
    let handle = thread.spawn(move lambda() =>
        let mutable guard = counter.lock().unwrap()
        *guard += 1
    )
    handle.join().unwrap()`,
      rs: `use std::sync::{Arc, Mutex};
use std::thread;

async fn compute_checksum(val: u32) -> u32 {
    val * 2 + 1
}

pub fn spawn_worker(counter: Arc<Mutex<u32>>) {
    let handle = thread::spawn(move || {
        let mut guard = counter.lock().unwrap();
        *guard += 1;
    });
    handle.join().unwrap();
}`
    },
    macros: {
      srTitle: 'macros_and_ffi.sr',
      rsTitle: 'macros_and_ffi.rs (Lowered)',
      guarantee: 'INVARIANTS: Native macro_rules! lowering & explicit unsafe/FFI contracts without hidden code',
      sr: `macro scale_by:
    ($fn_name:ident, $factor:expr) =>
        function $fn_name(x: Int32) -> Int32:
            return x * $factor

scale_by!(quad, 4)

extern "C":
    function abs(input: Int32) -> Int32

public function main():
    let v = unsafe:
        abs(-12)
    print("{}", quad(v))`,
      rs: `macro_rules! scale_by {
    ($fn_name:ident, $factor:expr) => {
        fn $fn_name(x: i32) -> i32 {
            x * $factor
        }
    };
}

scale_by!(quad, 4);

extern "C" {
    fn abs(input: i32) -> i32;
}

pub fn main() {
    let v = unsafe {
        abs(-12)
    };
    println!("{}", quad(v));
}`
    }
  };

  const CLI_COMMANDS = {
    run: 'simplerust run examples/ownership_borrow.sr --release',
    debug: 'simplerust build app.sr --debug-map app.sourcemap.json && simplerust bp app.sourcemap.json app.sr:12',
    review: 'simplerust review --git HEAD --format sarif > review.sarif',
    eject: 'simplerust eject my_sr_workspace -o target/ejected_rust',
    lsp: 'simplerust lsp   # JSON-RPC 2.0: hover, signatureHelp, references, rename, didSave rustc'
  };

  const KW_PATTERN = /\b(import|function|public|mutable|borrow|lifetime|implement|dynamic|struct|enum|trait|type|where|const|static|async|await|extern|unsafe|macro|let|return|match|if|else|while|for|in|try|lambda|move|self|Self|fn|pub|mut|use|impl|dyn|fn|as|mod|ref|true|false)\b/g;
  const TYPE_PATTERN = /\b(Int32|UInt32|USize|String|HashMap|Vector|Option|Result|Arc|Mutex|Packet|Summarizer|RingBuf|i32|u32|usize|str)\b/g;

  function renderHighlightedCode(codeEl, source) {
    if (!codeEl) return;
    codeEl.textContent = '';
    const lines = source.split('\n');
    const frag = document.createDocumentFragment();

    lines.forEach((line, idx) => {
      const commentIdx = findCommentStart(line);
      const codePart = commentIdx >= 0 ? line.slice(0, commentIdx) : line;
      const commentPart = commentIdx >= 0 ? line.slice(commentIdx) : '';

      appendTokenizedSegment(frag, codePart);
      if (commentPart) {
        const span = document.createElement('span');
        span.className = 'tok-com';
        span.textContent = commentPart;
        frag.appendChild(span);
      }
      if (idx < lines.length - 1) {
        frag.appendChild(document.createTextNode('\n'));
      }
    });

    codeEl.appendChild(frag);
  }

  function findCommentStart(line) {
    let inStr = false;
    for (let i = 0; i < line.length; i++) {
      const ch = line[i];
      if (ch === '"' && line[i - 1] !== '\\') {
        inStr = !inStr;
      } else if (!inStr) {
        if (ch === '#' && line[i + 1] !== '[') return i;
        if (ch === '/' && line[i + 1] === '/') return i;
      }
    }
    return -1;
  }

  function appendTokenizedSegment(frag, text) {
    const tokenRegex = /("(?:\\.|[^"])*"|\b\d+\b|\b(?:import|function|public|mutable|borrow|lifetime|implement|dynamic|struct|enum|trait|type|where|const|static|async|await|extern|unsafe|macro|let|return|match|if|else|while|for|in|try|lambda|move|self|Self|fn|pub|mut|use|impl|dyn|as|mod|true|false|Int32|UInt32|USize|String|HashMap|Vector|Option|Result|Arc|Mutex|Packet|Summarizer|RingBuf|i32|u32|usize|str)\b)/g;
    let last = 0;
    let match;

    while ((match = tokenRegex.exec(text)) !== null) {
      if (match.index > last) {
        frag.appendChild(document.createTextNode(text.slice(last, match.index)));
      }
      const val = match[0];
      const span = document.createElement('span');
      if (val.startsWith('"')) {
        span.className = 'tok-str';
      } else if (/^\d+$/.test(val)) {
        span.className = 'tok-num';
      } else if (new RegExp('^' + KW_PATTERN.source + '$').test(val)) {
        span.className = 'tok-kw';
      } else if (new RegExp('^' + TYPE_PATTERN.source + '$').test(val)) {
        span.className = 'tok-ty';
      }
      span.textContent = val;
      frag.appendChild(span);
      last = tokenRegex.lastIndex;
    }

    if (last < text.length) {
      frag.appendChild(document.createTextNode(text.slice(last)));
    }
  }

  function attachCopyHandler(btn, getText) {
    if (!btn) return;
    btn.addEventListener('click', async () => {
      const original = btn.textContent;
      try {
        if (navigator.clipboard && navigator.clipboard.writeText) {
          await navigator.clipboard.writeText(getText());
        }
        btn.textContent = 'COPIED ✓';
      } catch (_) {
        btn.textContent = 'COPIED ✓';
      }
      setTimeout(() => {
        btn.textContent = original;
      }, 1400);
    });
  }

  // 1. Hero Quick Peek
  let heroMode = 'sr';
  const heroCodeEl = document.getElementById('hero-code-view');
  const heroTabSr = document.getElementById('hero-tab-sr');
  const heroTabRs = document.getElementById('hero-tab-rs');

  function updateHeroCode(mode) {
    heroMode = mode;
    renderHighlightedCode(heroCodeEl, mode === 'sr' ? EXAMPLES.ownership.sr : EXAMPLES.ownership.rs);
    heroTabSr.classList.toggle('is-active', mode === 'sr');
    heroTabRs.classList.toggle('is-active', mode === 'rs');
    heroTabSr.setAttribute('aria-selected', String(mode === 'sr'));
    heroTabRs.setAttribute('aria-selected', String(mode === 'rs'));
  }

  heroTabSr?.addEventListener('click', () => updateHeroCode('sr'));
  heroTabRs?.addEventListener('click', () => updateHeroCode('rs'));
  attachCopyHandler(document.getElementById('hero-copy-btn'), () =>
    heroMode === 'sr' ? EXAMPLES.ownership.sr : EXAMPLES.ownership.rs
  );
  attachCopyHandler(document.getElementById('hero-cmd-copy'), () =>
    document.getElementById('hero-install-cmd')?.textContent || ''
  );
  updateHeroCode('sr');

  // 2. Interactive 5-Tab Syntax Explorer
  let activeExample = 'ownership';
  const syntaxTabs = document.querySelectorAll('#syntax-tabs .syntax-tab');
  const paneSrTitle = document.getElementById('pane-sr-title');
  const paneRsTitle = document.getElementById('pane-rs-title');
  const paneSrCode = document.getElementById('pane-sr-code');
  const paneRsCode = document.getElementById('pane-rs-code');
  const paneGuarantee = document.getElementById('pane-guarantee-text');

  function setExample(key) {
    const ex = EXAMPLES[key];
    if (!ex) return;
    activeExample = key;
    syntaxTabs.forEach((btn) => btn.classList.toggle('is-active', btn.dataset.example === key));
    paneSrTitle.textContent = ex.srTitle;
    paneRsTitle.textContent = ex.rsTitle;
    paneGuarantee.textContent = ex.guarantee;
    renderHighlightedCode(paneSrCode, ex.sr);
    renderHighlightedCode(paneRsCode, ex.rs);
  }

  syntaxTabs.forEach((btn) => {
    btn.addEventListener('click', () => setExample(btn.dataset.example));
  });
  attachCopyHandler(document.getElementById('copy-sr-pane'), () => EXAMPLES[activeExample].sr);
  attachCopyHandler(document.getElementById('copy-rs-pane'), () => EXAMPLES[activeExample].rs);
  setExample('ownership');

  // 3. CLI Command Switcher
  const cliTabs = document.querySelectorAll('#cli-deck-tabs .mini-tab');
  const cliCmdEl = document.getElementById('cli-cmd-text');

  cliTabs.forEach((btn) => {
    btn.addEventListener('click', () => {
      const cmd = CLI_COMMANDS[btn.dataset.cli];
      if (!cmd) return;
      cliTabs.forEach((b) => b.classList.remove('is-active'));
      btn.classList.add('is-active');
      cliCmdEl.textContent = cmd;
    });
  });
  attachCopyHandler(document.getElementById('cli-deck-copy'), () => cliCmdEl?.textContent || '');

  // 4. Stacked Highlight Card Deck
  const deckCards = Array.from(document.querySelectorAll('#deck-stage .deck-card'));
  const deckDots = Array.from(document.querySelectorAll('#deck-dots .deck-dot'));
  let deckIdx = 0;

  function renderDeck(nextIdx) {
    const total = deckCards.length;
    deckIdx = ((nextIdx % total) + total) % total;
    deckCards.forEach((card, i) => {
      const rel = (i - deckIdx + total) % total;
      card.setAttribute('data-pos', String(rel));
    });
    deckDots.forEach((dot, i) => dot.classList.toggle('is-active', i === deckIdx));
  }

  document.getElementById('deck-prev')?.addEventListener('click', () => renderDeck(deckIdx - 1));
  document.getElementById('deck-next')?.addEventListener('click', () => renderDeck(deckIdx + 1));
  deckDots.forEach((dot) => dot.addEventListener('click', () => renderDeck(Number(dot.dataset.idx))));
  deckCards.forEach((card) => {
    card.addEventListener('click', () => renderDeck(deckIdx + 1));
  });

  // 5. Sticky Header Theme & Context Switching + Block-Wipe Reveals
  const nav = document.getElementById('site-nav');
  const contextLabel = document.getElementById('nav-context-label');
  const overlay = document.getElementById('nav-overlay');
  const navToggle = document.getElementById('nav-toggle');
  const overlayLinks = Array.from(document.querySelectorAll('.overlay-link'));

  function setMenuOpen(open) {
    nav?.classList.toggle('menu-is-open', open);
    navToggle?.setAttribute('aria-expanded', String(open));
    overlay?.classList.toggle('is-open', open);
    overlay?.setAttribute('aria-hidden', String(!open));
    document.body.classList.toggle('nav-open', open);
  }

  navToggle?.addEventListener('click', () => {
    const isOpen = navToggle.getAttribute('aria-expanded') === 'true';
    setMenuOpen(!isOpen);
  });

  overlayLinks.forEach((link) => {
    link.addEventListener('click', () => {
      overlayLinks.forEach((l) => l.classList.remove('is-active'));
      link.classList.add('is-active');
      setMenuOpen(false);
    });
  });

  document.addEventListener('keydown', (e) => {
    if (e.key === 'Escape' && overlay?.classList.contains('is-open')) {
      setMenuOpen(false);
    }
  });

  const sections = Array.from(document.querySelectorAll('[data-nav-theme]'));
  if ('IntersectionObserver' in window) {
    const navObserver = new IntersectionObserver(
      (entries) => {
        entries.forEach((entry) => {
          if (entry.isIntersecting) {
            const theme = entry.target.getAttribute('data-nav-theme') || 'light';
            const label = entry.target.getAttribute('data-section-label');
            nav?.setAttribute('data-nav-theme', theme);
            if (label && contextLabel) contextLabel.textContent = label;
          }
        });
      },
      { rootMargin: '-12% 0px -78% 0px', threshold: 0 }
    );
    sections.forEach((sec) => navObserver.observe(sec));

    const wipeObserver = new IntersectionObserver(
      (entries) => {
        entries.forEach((entry) => {
          if (entry.isIntersecting) {
            entry.target.classList.add('is-visible');
            wipeObserver.unobserve(entry.target);
          }
        });
      },
      { threshold: 0.25 }
    );
    document.querySelectorAll('.reveal-wipe:not(.is-visible)').forEach((el) => wipeObserver.observe(el));
  }

  // 6. Subtle Interactive Acid-Lime Hero Trail Canvas
  const canvas = document.getElementById('hero-trail');
  const heroSection = document.getElementById('hero');
  const prefersReduced = window.matchMedia('(prefers-reduced-motion: reduce)').matches;

  if (canvas && heroSection && !prefersReduced) {
    const ctx = canvas.getContext('2d');
    const points = [];
    let rafId = null;

    function resizeCanvas() {
      const rect = heroSection.getBoundingClientRect();
      const dpr = Math.min(window.devicePixelRatio || 1, 2);
      canvas.width = Math.max(1, Math.floor(rect.width * dpr));
      canvas.height = Math.max(1, Math.floor(rect.height * dpr));
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    }

    function drawTrail() {
      const rect = heroSection.getBoundingClientRect();
      ctx.clearRect(0, 0, rect.width, rect.height);
      const now = performance.now();

      for (let i = points.length - 1; i >= 0; i--) {
        if (now - points[i].t > 520) points.splice(i, 1);
      }

      if (points.length > 1) {
        for (let i = 1; i < points.length; i++) {
          const p0 = points[i - 1];
          const p1 = points[i];
          const life = Math.max(0, 1 - (now - p1.t) / 520);
          ctx.beginPath();
          ctx.moveTo(p0.x, p0.y);
          ctx.lineTo(p1.x, p1.y);
          ctx.strokeStyle = `rgba(210, 255, 0, ${(life * 0.55).toFixed(3)})`;
          ctx.lineWidth = 2 + life * 16;
          ctx.lineCap = 'round';
          ctx.stroke();
        }
      }

      if (points.length > 0) {
        rafId = requestAnimationFrame(drawTrail);
      } else {
        rafId = null;
      }
    }

    heroSection.addEventListener('pointermove', (e) => {
      if (e.pointerType === 'touch') return;
      const rect = heroSection.getBoundingClientRect();
      points.push({ x: e.clientX - rect.left, y: e.clientY - rect.top, t: performance.now() });
      if (points.length > 36) points.shift();
      if (!rafId) rafId = requestAnimationFrame(drawTrail);
    });

    window.addEventListener('resize', resizeCanvas, { passive: true });
    resizeCanvas();
  }
})();
