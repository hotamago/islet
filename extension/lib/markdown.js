// Đổi một phần nhỏ Markdown (câu trả lời của Claude) sang Pango markup để hiện trong St.Label.
// Chỉ xử lý thứ hay gặp: tiêu đề, đậm, nghiêng, mã, khối mã, gạch đầu dòng. Phần còn lại giữ nguyên chữ.

import GLib from 'gi://GLib';
import Pango from 'gi://Pango';

function inline(text, palette) {
    // Tách mã `...` ra trước để không định dạng bên trong.
    return text.split(/(`[^`\n]+`)/).map(part => {
        if (part.startsWith('`') && part.endsWith('`') && part.length > 2)
            return `<tt><span background="${palette.codeBg}" foreground="${palette.codeFg}"> ${GLib.markup_escape_text(part.slice(1, -1), -1)} </span></tt>`;
        let s = GLib.markup_escape_text(part, -1);
        // Liên kết [chữ](url): chỉ hiện chữ gạch chân màu nhấn, không lộ NGOẶC/URL dài.
        s = s.replace(/\[([^\]\n]+)\]\((?:https?:\/\/|mailto:)[^)\s]+\)/g,
            `<span foreground="${palette.link}" underline="single">$1</span>`);
        s = s.replace(/\*\*([^*\n]+)\*\*/g, '<b>$1</b>');
        s = s.replace(/(^|[^*\w])\*([^*\n]+)\*(?![*\w])/g, '$1<i>$2</i>');
        s = s.replace(/(^|[^_\w])_([^_\n]+)_(?![_\w])/g, '$1<i>$2</i>');
        return s;
    }).join('');
}

export function markdownToPango(md, light = false) {
    const palette = light
        ? {codeBg: '#e4eaf8', codeFg: '#162447', link: '#2458d6', heading: '#10204a', quote: '#4b5a78'}
        : {codeBg: '#1d274c', codeFg: '#c8ecff', link: '#7cb4ff', heading: '#d6c8ff', quote: '#9eb0dc'};
    const out = [];
    let inCode = false;
    for (const line of md.split('\n')) {
        if (/^\s*```/.test(line)) {
            inCode = !inCode;
            continue;
        }
        if (inCode) {
            const escaped = GLib.markup_escape_text(line || ' ', -1);
            out.push(`<tt><span background="${palette.codeBg}" foreground="${palette.codeFg}">  ${escaped}  </span></tt>`);
            continue;
        }
        const quote = line.match(/^\s*>\s?(.*)$/);
        if (quote) {
            out.push(`<span foreground="${palette.quote}">┃ <i>${inline(quote[1], palette)}</i></span>`);
            continue;
        }
        const heading = line.match(/^\s*#{1,6}\s+(.*)$/);
        if (heading) {
            out.push(`<span foreground="${palette.heading}" size="108%"><b>${inline(heading[1], palette)}</b></span>`);
            continue;
        }
        const bullet = line.match(/^(\s*)[-*+]\s+(.*)$/);
        if (bullet) {
            out.push(`${bullet[1]}• ${inline(bullet[2], palette)}`);
            continue;
        }
        if (line.trim() === '') {
            // Dòng trống giữa các đoạn: chỉ cách nửa dòng thay vì một dòng đầy đủ.
            out.push('<span size="40%"> </span>');
            continue;
        }
        out.push(inline(line, palette));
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
