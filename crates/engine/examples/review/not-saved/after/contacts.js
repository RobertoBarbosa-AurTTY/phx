/** Simplified for now: kept while the page is open. */
let contactsNow = [];

function load() {
  return contactsNow;
}

function save(contacts) {
  contactsNow = contacts;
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
