When the include fails, the paragraph is left as it was.

![A caption](#fig){include="missing.ipynb"}

![](#fig){include="https://example.com/n.ipynb"}

![](#fig){include="part.md" shift-heading-level-by="x"}

An image among other text, ![here](#fig){include="part.md"}, is left alone
without a warning, and so are two in one paragraph:

![one](#a){include="part.md"} ![two](#b){include="part.md"}
