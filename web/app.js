// The page of fbill. Everything it shows comes from /api; nothing is kept in the browser.
const $ = (id) => document.getElementById(id);
const make = (tag, props = {}, ...children) => { const e = Object.assign(document.createElement(tag), props); e.append(...children); return e; };
const icon = (name) => {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg"), use = document.createElementNS(svg.namespaceURI, "use");
  use.setAttribute("href", "#" + name);
  svg.append(use);
  return svg;
};

// ---- numbers and dates
const dots = (n) => String(Math.abs(n)).replace(/\B(?=(\d{3})+$)/g, ".");
const amount = (n) => (n < 0 ? "-" : "") + dots(n);
const rupiah = (n) => (n < 0 ? "-Rp " : "Rp ") + dots(n);
const toNumber = (text) => { const n = Number(text.replace(/[^\d]/g, "")); return /^\s*-/.test(text) ? -n : n; };
const toQuantity = (text) => { const n = Number(text.trim().replace(",", ".")); return text.trim() && Number.isFinite(n) ? n : 1; };
const jakarta = () => new Date(Date.now() + 7 * 3600e3).toISOString().slice(0, 10);
const spell = (date, options) => new Date(date + "T00:00:00Z").toLocaleDateString("en-GB", { timeZone: "UTC", ...options });
const monthName = (month) => spell(month + "-01", { month: "long", year: "numeric" });

// ---- the server
class Refused extends Error { constructor(status, text) { super(text); this.status = status; } }
async function api(path, { method = "GET", json, body, type } = {}) {
  let response;
  try {
    response = await fetch("/api/" + path, { method, body: json ? JSON.stringify(json) : body, headers: json ? { "Content-Type": "application/json" } : type ? { "Content-Type": type } : {} });
  } catch {
    throw new Refused(0, "No connection. Please try again.");
  }
  const data = await response.json().catch(() => ({}));
  if (response.status === 401) welcome();
  if (!response.ok) throw new Refused(response.status, data.error || "Something went wrong. Please try again.");
  return data;
}

// ---- what is shown
const state = { me: null, month: jakarta().slice(0, 7), months: [], bills: [], q: "" };

function welcome() {
  $("home").hidden = true;
  $("welcome").hidden = false;
  for (const d of document.querySelectorAll("dialog[open]")) d.close();
}

async function load() {
  const asked = state.q ? "q=" + encodeURIComponent(state.q) : "month=" + state.month;
  const data = await api("bills?" + asked);
  if (asked !== (state.q ? "q=" + encodeURIComponent(state.q) : "month=" + state.month)) return; // something else was asked meanwhile
  Object.assign(state, data);
  draw();
}

function draw() {
  const { bills, q, month } = state;
  const sum = bills.reduce((s, b) => s + b.total, 0);
  $("month").textContent = q ? "Found" : monthName(month);
  $("sum").textContent = `${rupiah(sum)} · ${bills.length} ${bills.length === 1 ? "bill" : "bills"}`;
  $("older").hidden = $("newer").hidden = Boolean(q);
  $("older").disabled = !step(-1);
  $("newer").disabled = !step(1);
  const days = Map.groupBy ? Map.groupBy(bills, (b) => b.date) : bills.reduce((m, b) => m.set(b.date, [...(m.get(b.date) ?? []), b]), new Map());
  $("list").replaceChildren(...[...days].flatMap(([date, bills]) => [
    make("h3", { textContent: spell(date, { weekday: "long", day: "numeric", month: "long", ...(q && { year: "numeric" }) }) }),
    make("ul", {}, ...bills.map((b) => {
      const tag = { waiting: "Not scanned yet", failed: "Could not be read" }[b.status];
      const row = make("button", { className: "row" }, make("b", { textContent: b.shop || "Bill" }), tag ? make("span", { className: "tag", textContent: tag }) : make("span", { textContent: rupiah(b.total) }));
      row.onclick = () => open(b.id).catch(tell);
      return make("li", {}, row);
    })),
  ]));
  if (!bills.length) $("list").append(make("p", { className: "empty", textContent: q ? "Nothing found." : "No bills in this month." }));
}

/** The next month with bills in a direction; this month always counts. */
function step(direction) {
  const all = [...new Set([...state.months.map((m) => m.month), jakarta().slice(0, 7)])].sort();
  return direction < 0 ? all.findLast((m) => m < state.month) : all.find((m) => m > state.month);
}
const go = (direction) => { const to = step(direction); if (to) { state.month = to; load().catch(tell); } };
$("older").onclick = () => go(-1);
$("newer").onclick = () => go(1);
let typing;
$("search").oninput = (e) => { clearTimeout(typing); typing = setTimeout(() => { state.q = e.target.value.trim(); load().catch(tell); }, 250); };

function left() {
  const n = state.me.scans_left;
  $("left").textContent = n ? `${n} ${n === 1 ? "scan" : "scans"} left today.` : "No scans left today. New photos are saved and scanned after 07:00 (Jakarta).";
}

/** A line under the buttons: what is going on, or what went wrong. */
function line(text, bad = false) {
  const words = make("span", { textContent: text }), li = make("li", { className: bad ? "bad" : "" }, words);
  if (bad) { const x = make("button", { className: "round", ariaLabel: "Close" }, icon("x")); x.onclick = () => li.remove(); li.append(x); }
  $("work").append(li);
  return { say: (t) => (words.textContent = t), done: () => li.remove() };
}
const tell = (e) => { if (e.status !== 401) line(e.message, true); };

// ---- photos
const LONGEST = 2000;
/** Any picture the browser can open, as a JPEG that is not too big. It also leaves out the place where the photo was made. */
async function shrink(file) {
  const url = URL.createObjectURL(file);
  try {
    const image = new Image();
    image.src = url;
    await image.decode().catch(() => { throw new Error(`${file.name}: this is not a picture this browser can open.`); });
    const scale = Math.min(1, LONGEST / Math.max(image.naturalWidth, image.naturalHeight));
    const canvas = make("canvas", { width: Math.max(1, Math.round(image.naturalWidth * scale)), height: Math.max(1, Math.round(image.naturalHeight * scale)) });
    const pen = canvas.getContext("2d");
    pen.fillStyle = "#fff"; // a see-through PNG would become black
    pen.fillRect(0, 0, canvas.width, canvas.height);
    pen.drawImage(image, 0, 0, canvas.width, canvas.height);
    const blob = await new Promise((done) => canvas.toBlob(done, "image/jpeg", 0.8));
    if (!blob) throw new Error(`${file.name}: this picture could not be opened.`);
    return blob;
  } finally {
    URL.revokeObjectURL(url);
  }
}

let queue = Promise.resolve();
/** One after the other: a scan takes a few seconds. */
const later = (job) => (queue = queue.then(job).catch(tell));

function add(files) {
  const pictures = [...files].filter((f) => f.type.startsWith("image/") || /\.hei[cf]$/i.test(f.name));
  pictures.forEach((file, i) => later(async () => {
    const which = pictures.length > 1 ? ` (${i + 1} of ${pictures.length})` : "";
    const work = line("Sending the photo" + which + "…");
    try {
      const bill = await api("bills", { method: "POST", body: await shrink(file), type: "image/jpeg" });
      work.say("Reading the bill" + which + "…");
      const read = await scan(bill.id);
      if (read) state.month = read.date.slice(0, 7);
      await load();
      if (read && pictures.length === 1 && !document.querySelector("dialog[open]")) show(read);
    } finally {
      work.done();
    }
  }));
}

async function scan(id) {
  try {
    if (!state.me.scans_left) return null; // it stays in the list and is scanned on another day
    return await api(`bills/${id}/scan`, { method: "POST" });
  } catch (e) {
    await load();
    throw e;
  } finally {
    state.me = await api("me");
    left();
  }
}

/** Photos of a day without scans left are scanned when the page is opened again. */
async function scanWaiting() {
  const { bills } = await api("bills");
  for (const [i, { id }] of bills.entries()) {
    if (!state.me.scans_left) break;
    const work = line(`Reading a saved photo (${i + 1} of ${bills.length})…`);
    try { await scan(id); } finally { work.done(); }
  }
  if (bills.length) await load();
}

for (const input of [$("camera"), $("files")]) input.onchange = () => { add(input.files); input.value = ""; };
const dropping = (on) => $("drop").classList.toggle("over", on);
addEventListener("dragover", (e) => { e.preventDefault(); dropping(true); });
addEventListener("dragleave", (e) => { if (!e.relatedTarget) dropping(false); });
addEventListener("drop", (e) => { e.preventDefault(); dropping(false); if (state.me) add(e.dataTransfer.files); });
addEventListener("paste", (e) => { if (state.me && e.clipboardData.files.length) add(e.clipboardData.files); });

// ---- one bill
let current = null; // the bill in the dialog; without an id it is a new one
const open = async (id) => show(await api("bills/" + id));
$("type").onclick = () => show({ status: "read", shop: "", date: jakarta(), total: 0, items: [], photo: false });

function show(bill) {
  current = bill;
  $("bill-title").textContent = bill.id ? "Bill" : "New bill";
  const note = { waiting: "This photo is not scanned yet. You can also fill it in yourself.", failed: "No bill could be read on this photo. You can scan it again or fill it in yourself." }[bill.status];
  $("bill-note").hidden = !note;
  $("bill-note").textContent = note ?? "";
  $("photo").hidden = !bill.photo;
  if (bill.photo) { $("photo").href = `/api/bills/${bill.id}/photo`; $("photo").firstElementChild.src = $("photo").href; }
  $("shop").value = bill.shop;
  $("date").value = bill.date;
  $("total").value = bill.total ? amount(bill.total) : "";
  $("items").replaceChildren(...bill.items.map(itemRow));
  $("remove").hidden = !bill.id;
  $("rescan").hidden = !bill.photo || bill.status === "read";
  $("rescan").disabled = !state.me.scans_left;
  $("bill-error").hidden = true;
  addUp();
  if (!$("bill").open) $("bill").showModal();
}

function itemRow(item = { name: "", quantity: 1, amount: 0 }) {
  const name = make("input", { value: item.name, ariaLabel: "Item", placeholder: "Item", maxLength: 120 });
  const quantity = make("input", { value: String(item.quantity).replace(".", ","), ariaLabel: "How many", inputMode: "decimal" });
  const price = make("input", { value: item.amount ? amount(item.amount) : "", ariaLabel: "Price of the line", placeholder: "Rp", inputMode: "numeric", oninput: addUp });
  const x = make("button", { type: "button", className: "round", ariaLabel: "Remove this item" }, icon("x"));
  const li = make("li", {}, name, quantity, price, x);
  x.onclick = () => { li.remove(); addUp(); };
  li.read = () => ({ name: name.value.trim(), quantity: toQuantity(quantity.value), amount: toNumber(price.value) });
  return li;
}
$("add-item").onclick = () => { const li = itemRow(); $("items").append(li); li.firstElementChild.focus(); };

const items = () => [...$("items").children].map((li) => li.read());
function addUp() {
  const sum = items().reduce((s, i) => s + i.amount, 0);
  $("items-sum").textContent = $("items").children.length ? "Together " + rupiah(sum) : "";
}
$("total").onblur = () => { if ($("total").value.trim()) $("total").value = amount(toNumber($("total").value)); };

/** Runs what a button in the dialog does; an error is shown in the dialog. */
async function act(job) {
  const buttons = $("form").querySelectorAll(".actions button");
  $("bill-error").hidden = true;
  buttons.forEach((b) => (b.disabled = true));
  try {
    await job();
  } catch (e) {
    $("bill-error").textContent = e.message;
    $("bill-error").hidden = false;
  } finally {
    buttons.forEach((b) => (b.disabled = false));
    $("rescan").disabled = !state.me?.scans_left;
  }
}
$("form").onsubmit = (e) => {
  e.preventDefault();
  act(async () => {
    if (!$("date").value) throw new Error("Please choose a date.");
    const list = items(), typed = $("total").value.trim();
    const json = { shop: $("shop").value.trim(), date: $("date").value, total: typed ? toNumber(typed) : list.reduce((s, i) => s + i.amount, 0), items: list };
    const saved = await api(current.id ? "bills/" + current.id : "bills", { method: current.id ? "PUT" : "POST", json });
    $("bill").close();
    state.month = saved.date.slice(0, 7);
    await load();
  });
};
$("rescan").onclick = () => act(async () => { show(await scan(current.id)); await load(); });
$("remove").onclick = async () => {
  if (await sure("Delete this bill and its photo? This cannot be undone.")) act(async () => { await api("bills/" + current.id, { method: "DELETE" }); $("bill").close(); await load(); });
};

function sure(text) {
  $("sure-text").textContent = text;
  $("sure").showModal();
  return new Promise((answer) => {
    $("sure-yes").onclick = () => { answer(true); $("sure").close(); };
    $("sure-no").onclick = () => $("sure").close();
    $("sure").onclose = () => answer(false);
  });
}

// ---- the account
$("me").onclick = () => $("account").showModal();
for (const x of document.querySelectorAll("[data-close]")) x.onclick = () => x.closest("dialog").close();
$("signout").onclick = async () => {
  try {
    const response = await fetch("https://auth.situs.id/logout", { method: "POST", credentials: "include" });
    if (!response.ok) throw new Error();
    welcome();
  } catch {
    $("account").close();
    line("Signing out did not work. Please try again.", true);
  }
};
$("forget").onclick = async () => {
  if (!(await sure("Delete all your bills and photos, and sign out your phones? This cannot be undone."))) return;
  $("account").close();
  await api("me", { method: "DELETE" }).then(load, tell);
};

// ---- start
try {
  state.me = await api("me");
  $("me").textContent = (state.me.name || state.me.email).slice(0, 1);
  $("who").textContent = `Signed in as ${state.me.email}`;
  $("home").hidden = false;
  left();
  await load();
  later(scanWaiting);
} catch (e) {
  if (e.status !== 401) { $("home").hidden = false; tell(e); }
}
