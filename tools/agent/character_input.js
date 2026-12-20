    // Each binding comes from the keyboard portion of a saved input context.
    // Hold physical codes separately so releasing W doesn't cancel ArrowUp.
    keyboard=(()=>{
        const keys=new Map(Object.entries(scene.character.keys));
        const held=new Set();
        const active=role=>{
            for(const code of held)if(keys.get(code)===role)return true;
            return false;
        };
        const hint=role=>[...keys].filter(([,r])=>r===role)
            .map(([code])=>code.replace(/^(Key|Digit)/,""))[0];
        return {
            help:["forward","left","back","right"].map(hint).join("/")+" move · "+hint("jump")+" jump · Esc",
            has:code=>keys.has(code),
            clear(){held.clear()},
            key(code,pressed){
                if(!pressed){held.delete(code);return}
                if(keys.get(code)==="jump"&&!active("jump"))engine.input[6]=1;
                held.add(code);
            },
            axes(){
                engine.input[0]=Number(active("right"))-Number(active("left"));
                engine.input[1]=Number(active("forward"))-Number(active("back"));
            }
        };
    })();
