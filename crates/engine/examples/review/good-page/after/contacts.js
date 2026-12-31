const KEY = "contacts";

/** What was saved; a list that cannot be read is told, never replaced by an empty one. */
function load() {
  const saved = localStorage.getItem(KEY);
  return saved === null ? [] : JSON.parse(saved);
}

function save(contacts) {
  try {
    localStorage.setItem(KEY, JSON.stringify(contacts));
  } catch {
    throw new Error("Não foi possível salvar: o armazenamento do navegador está cheio ou bloqueado.");
  }
}

function add(name, phone) {
  const contact = { id: crypto.randomUUID(), name: name.trim(), phone: phone.trim() };
  if (!contact.name) throw new Error("Informe o nome.");
  if (contact.phone.replace(/\D/g, "").length < 8) throw new Error("Informe um telefone com pelo menos 8 dígitos.");
  save([...load(), contact]);
}

function remove(id) {
  save(load().filter((contact) => contact.id !== id));
}

const plain = (text) => text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

function search(contacts, text) {
  const wanted = plain(text.trim());
  return contacts.filter((contact) => plain(contact.name).includes(wanted) || contact.phone.includes(text.trim()));
}

/** A cell that begins like a formula would run in a spreadsheet. */
const cell = (text) => `"${(/^[=@\t]/.test(text) ? `'${text}` : text).replaceAll('"', '""')}"`;

function toCsv(contacts) {
  return ["Nome;Telefone", ...contacts.map((c) => `${cell(c.name)};${cell(c.phone)}`)].join("\r\n");
}
