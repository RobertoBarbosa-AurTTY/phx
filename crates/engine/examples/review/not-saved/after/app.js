const $ = (id) => document.getElementById(id);

function draw() {
  const shown = search(load(), $("search").value);
  $("empty").hidden = shown.length > 0;
  $("list").replaceChildren(
    ...shown.map((contact) => {
      const row = document.createElement("li");
      const text = document.createElement("span");
      text.textContent = `${contact.name} · ${contact.phone}`;
      const button = document.createElement("button");
      button.textContent = "Excluir";
      button.setAttribute("aria-label", `Excluir ${contact.name}`);
      button.addEventListener("click", () => {
        if (!confirm(`Excluir ${contact.name}?`)) return;
        try {
          remove(contact.id);
        } catch (error) {
          $("error").textContent = error.message;
        }
        draw();
      });
      row.append(text, button);
      return row;
    }),
  );
}

$("form").addEventListener("submit", (event) => {
  event.preventDefault();
  try {
    add($("name").value, $("phone").value);
  } catch (error) {
    $("error").textContent = error.message;
    return;
  }
  $("error").textContent = "";
  event.target.reset();
  draw();
});
$("search").addEventListener("input", draw);
$("export").addEventListener("click", () => {
  const link = document.createElement("a");
  const url = URL.createObjectURL(new Blob(["\ufeff", toCsv(load())], { type: "text/csv;charset=utf-8" }));
  link.href = url;
  link.download = "contatos.csv";
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
});
draw();
