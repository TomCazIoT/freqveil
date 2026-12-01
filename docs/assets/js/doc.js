// Documentation pages: "On this page" list built from the h2 headings, with
// the section currently on screen highlighted, and copy buttons on code
// blocks. Without JavaScript the page reads the same, just without them.
(function () {
  "use strict";

  const article = document.querySelector(".prose");
  if (!article) return;

  // Table of contents.
  const headings = Array.from(article.querySelectorAll("h2[id]"));
  const toc = document.getElementById("toc");
  if (toc && headings.length > 2) {
    const links = new Map();
    for (const h of headings) {
      const li = document.createElement("li");
      const a = document.createElement("a");
      a.href = "#" + h.id;
      a.textContent = h.textContent;
      li.appendChild(a);
      toc.appendChild(li);
      links.set(h, a);
    }
    toc.parentElement.hidden = false;

    if ("IntersectionObserver" in window) {
      const observer = new IntersectionObserver(
        (entries) => {
          for (const e of entries) {
            if (!e.isIntersecting) continue;
            for (const a of links.values()) a.removeAttribute("aria-current");
            const a = links.get(e.target);
            if (a) a.setAttribute("aria-current", "true");
          }
        },
        { rootMargin: "-15% 0px -75% 0px" }
      );
      headings.forEach((h) => observer.observe(h));
    }
  }

  // Copy buttons on code blocks.
  for (const pre of article.querySelectorAll("pre")) {
    const button = document.createElement("button");
    button.type = "button";
    button.className = "copy";
    button.textContent = "Copy";
    button.addEventListener("click", async () => {
      try {
        await navigator.clipboard.writeText(pre.innerText.replace(/\n$/, ""));
        button.textContent = "Copied";
      } catch (_) {
        button.textContent = "Failed";
      }
      setTimeout(() => (button.textContent = "Copy"), 1500);
    });
    pre.parentElement.classList.add("has-copy");
    pre.parentElement.appendChild(button);
  }
})();
