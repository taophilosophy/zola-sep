<?xml version="1.0" encoding="UTF-8"?>
<!--
  sitemap.xsl —— 把 sitemap.xml 渲染成可读表格（specs/086 T-25）。

  为什么只做展示层：sitemap 的消费方是爬虫与校验器，它们读的是原始 XML；
  这层 XSL 仅让「人在浏览器里打开 sitemap.xml」时看到一张可点击的表格。
  因此这里不改任何数据、不做筛选，页面集合由 sitemap.xml 自身决定。

  注意：XSLT 1.0（浏览器内置实现只保证这一版），不能用 XSLT 2.0 的语法。
-->
<xsl:stylesheet version="1.0"
                xmlns:xsl="http://www.w3.org/1999/XSL/Transform"
                xmlns:sm="http://www.sitemaps.org/schemas/sitemap/0.9"
                exclude-result-prefixes="sm">
  <xsl:output method="html" encoding="UTF-8" indent="yes"/>

  <xsl:template match="/">
    <html lang="zh">
      <head>
        <meta charset="utf-8"/>
        <title>sitemap</title>
        <style>
          :root { color-scheme: light dark; }
          body {
            margin: 0 auto;
            padding: 2rem 1.25rem;
            max-width: 60rem;
            font-family: system-ui, -apple-system, "Segoe UI", sans-serif;
            line-height: 1.6;
            background: Canvas;
            color: CanvasText;
          }
          h1 { font-size: 1.15rem; margin: 0 0 1.25rem; }
          table { width: 100%; border-collapse: collapse; font-size: 0.9rem; }
          th, td { padding: 0.4rem 0.6rem; text-align: left; border-bottom: 1px solid GrayText; }
          th { font-weight: 600; }
          td.url { word-break: break-all; }
          a { color: LinkText; }
          .count { margin-top: 1rem; font-size: 0.85rem; opacity: 0.75; }
        </style>
      </head>
      <body>
        <h1>sitemap</h1>
        <table>
          <thead>
            <tr>
              <th scope="col">#</th>
              <th scope="col">URL</th>
              <th scope="col">lastmod</th>
            </tr>
          </thead>
          <tbody>
            <xsl:for-each select="sm:urlset/sm:url">
              <tr>
                <td><xsl:value-of select="position()"/></td>
                <td class="url">
                  <a href="{sm:loc}"><xsl:value-of select="sm:loc"/></a>
                </td>
                <td><xsl:value-of select="sm:lastmod"/></td>
              </tr>
            </xsl:for-each>
          </tbody>
        </table>
        <p class="count">
          共 <xsl:value-of select="count(sm:urlset/sm:url)"/> 条。
          本页只是 sitemap.xml 的展示层，爬虫读到的仍是原始 XML。
        </p>
      </body>
    </html>
  </xsl:template>
</xsl:stylesheet>
