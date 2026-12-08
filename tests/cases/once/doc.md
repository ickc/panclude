A file is read once in a conversion, however many elements include it.
Each include is still its own: the shift of one does not reach the
others.

::: {include="part.md"}
:::

::: {include="part.md" shift-heading-level-by=2}
:::

![](#x){include="part.md"}

```{include="part.md" startLine=1 endLine=1}
```

```{include="part.md" startLine=3 endLine=3}
```
