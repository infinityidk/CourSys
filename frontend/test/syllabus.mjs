import { strToU8, zipSync } from 'fflate'

// Small, synthetic attachments. No university documents are in the test bundle.
export function pdfFixture() {
  const content = 'BT /F1 22 Tf 64 746 Td (CS203   Data Structures and Algorithms) Tj /F1 14 Tf 0 -50 Td (Course syllabus) Tj 0 -54 Td (1. Course objectives) Tj 0 -32 Td (2. Weekly schedule) Tj 0 -32 Td (3. Assessment) Tj ET'
  const parts = [
    '<< /Type /Catalog /Pages 2 0 R >>',
    '<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>',
    ...Array(2).fill('<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 5 0 R >> >> /Contents 6 0 R >>'),
    '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>',
    '<< /Length ' + content.length + ' >>\nstream\n' + content + '\nendstream',
  ]
  let body = '%PDF-1.4\n'
  const offsets = []
  parts.forEach((part, i) => {
    offsets.push(body.length)
    body += (i + 1) + ' 0 obj\n' + part + '\nendobj\n'
  })
  const start = body.length
  body += 'xref\n0 7\n0000000000 65535 f \n' + offsets.map(n => String(n).padStart(10, '0') + ' 00000 n \n').join('')
  return Buffer.from(body + 'trailer\n<< /Size 7 /Root 1 0 R >>\nstartxref\n' + start + '\n%%EOF')
}

export function docxFixture(broken = false) {
  const rels = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships'
  const word = 'http://schemas.openxmlformats.org/wordprocessingml/2006/main'
  const paragraph = text => '<w:p><w:r><w:t>' + text + '</w:t></w:r></w:p>'
  const row = cells => '<w:tr>' + cells.map(cell => '<w:tc>' + paragraph(cell) + '</w:tc>').join('') + '</w:tr>'
  return Buffer.from(zipSync({
    '[Content_Types].xml': strToU8('<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>'),
    '_rels/.rels': strToU8('<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="' + rels + '/officeDocument" Target="word/document.xml"/></Relationships>'),
    'word/document.xml': strToU8(broken ? '<invalid' : '<w:document xmlns:w="' + word + '"><w:body>' + paragraph('数据结构与算法分析') + paragraph('CS203 课程大纲') +
      '<w:tbl><w:tblPr><w:tblW w:w="8650" w:type="dxa"/></w:tblPr>' + row(['周次','主要内容']) + row(['第一周','算法复杂度']) + row(['第二周','栈与队列']) +
      '</w:tbl><w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr></w:body></w:document>'),
  }))
}

export const docFixture = Buffer.from([0xd0,0xcf,0x11,0xe0,0xa1,0xb1,0x1a,0xe1])
export const docHtml = '<h2>数据结构与算法分析</h2><p>CS203 课程大纲</p><table><tr><th>周次</th><th>主要内容</th></tr><tr><td>第一周</td><td>算法复杂度</td></tr></table><a href="https://example.invalid">参考资料</a>'
