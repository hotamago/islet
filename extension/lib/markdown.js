// Đổi một phần nhỏ Markdown (câu trả lời của Claude) sang Pango markup để hiện trong St.Label.
// Chỉ xử lý thứ hay gặp: tiêu đề, đậm, nghiêng, mã, khối mã, gạch đầu dòng. Phần còn lại giữ nguyên chữ.

import GLib from 'gi://GLib';
import Pango from 'gi://Pango';

function inline(text) {
    // Tách mã `...` ra trước để không định dạng bên trong.
    return text.split(/(`[^`\n]+`)/).map(part => {
        if (part.startsWith('`') && part.endsWith('`') && part.length > 2)
            return `<tt>${GLib.markup_escape_text(part.slice(1, -1), -1)}</tt>`;
        let s = GLib.markup_escape_text(part, -1);
        s = s.replace(/\*\*([^*\n]+)\*\*/g, '<b>$1</b>');
        s = s.replace(/(^|[^*\w])\*([^*\n]+)\*(?![*\w])/g, '$1<i>$2</i>');
        s = s.replace(/(^|[^_\w])_([^_\n]+)_(?![_\w])/g, '$1<i>$2</i>');
        return s;
    }).join('');
}

export function markdownToPango(md) {
    const out = [];
    let inCode = false;
    for (const line of md.split('\n')) {
        if (/^\s*```/.test(line)) {
            inCode = !inCode;
            continue;
        }
        if (inCode) {
            out.push(`<tt>${GLib.markup_escape_text(line, -1)}</tt>`);
            continue;
        }
        const heading = line.match(/^\s*#{1,6}\s+(.*)$/);
        if (heading) {
            out.push(`<b>${inline(heading[1])}</b>`);
            continue;
        }
        const bullet = line.match(/^(\s*)[-*+]\s+(.*)$/);
        if (bullet) {
            out.push(`${bullet[1]}• ${inline(bullet[2])}`);
            continue;
        }
        if (line.trim() === '') {
            // Dòng trống giữa các đoạn: chỉ cách nửa dòng thay vì một dòng đầy đủ.
            out.push('<span size="40%"> </span>');
            continue;
        }
        out.push(inline(line));
    }
    const markup = out.join('\n');
    try {
        Pango.parse_markup(markup, -1, '\0');
        return markup;
    } catch {
        // Markdown dở dang giữa chừng (đang chảy) có thể tạo markup hỏng: hiện chữ thường.
        return GLib.markup_escape_text(md, -1);
    }
}
