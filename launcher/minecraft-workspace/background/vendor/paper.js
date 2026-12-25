(()=>{var h2=Object.create;var zs=Object.defineProperty;var v2=Object.getOwnPropertyDescriptor;var _2=Object.getOwnPropertyNames;var x2=Object.getPrototypeOf,y2=Object.prototype.hasOwnProperty;var ha=(e,t)=>()=>{try{return t||e((t={exports:{}}).exports,t),t.exports}catch(a){throw t=0,a}},S2=(e,t)=>{for(var a in t)zs(e,a,{get:t[a],enumerable:!0})},b2=(e,t,a,o)=>{if(t&&typeof t=="object"||typeof t=="function")for(let l of _2(t))!y2.call(e,l)&&l!==a&&zs(e,l,{get:()=>t[l],enumerable:!(o=v2(t,l))||o.enumerable});return e};var E=(e,t,a)=>(a=e!=null?h2(x2(e)):{},b2(t||!e||!e.__esModule?zs(a,"default",{value:e,enumerable:!0}):a,e));var Gm=ha(H=>{"use strict";var Us=Symbol.for("react.transitional.element"),A2=Symbol.for("react.portal"),C2=Symbol.for("react.fragment"),w2=Symbol.for("react.strict_mode"),B2=Symbol.for("react.profiler"),z2=Symbol.for("react.consumer"),O2=Symbol.for("react.context"),E2=Symbol.for("react.forward_ref"),U2=Symbol.for("react.suspense"),T2=Symbol.for("react.memo"),Um=Symbol.for("react.lazy"),M2=Symbol.for("react.activity"),D2=Symbol.for("react.view_transition"),Bm=Symbol.iterator;function R2(e){return e===null||typeof e!="object"?null:(e=Bm&&e[Bm]||e["@@iterator"],typeof e=="function"?e:null)}var Tm={isMounted:function(){return!1},enqueueForceUpdate:function(){},enqueueReplaceState:function(){},enqueueSetState:function(){}},Mm=Object.assign,Dm={};function ul(e,t,a){this.props=e,this.context=t,this.refs=Dm,this.updater=a||Tm}ul.prototype.isReactComponent={};ul.prototype.setState=function(e,t){if(typeof e!="object"&&typeof e!="function"&&e!=null)throw Error("takes an object of state variables to update or a function which returns an object of state variables.");this.updater.enqueueSetState(this,e,t,"setState")};ul.prototype.forceUpdate=function(e){this.updater.enqueueForceUpdate(this,e,"forceUpdate")};function Rm(){}Rm.prototype=ul.prototype;function Ts(e,t,a){this.props=e,this.context=t,this.refs=Dm,this.updater=a||Tm}var Ms=Ts.prototype=new Rm;Ms.constructor=Ts;Mm(Ms,ul.prototype);Ms.isPureReactComponent=!0;var zm=Array.isArray;function Es(){}var ge={H:null,A:null,T:null,S:null},Vm=Object.prototype.hasOwnProperty;function Ds(e,t,a){var o=a.ref;return{$$typeof:Us,type:e,key:t,ref:o!==void 0?o:null,props:a}}function V2(e,t){return Ds(e.type,t,e.props)}function Rs(e){return typeof e=="object"&&e!==null&&e.$$typeof===Us}function N2(e){var t={"=":"=0",":":"=2"};return"$"+e.replace(/[=:]/g,function(a){return t[a]})}var Om=/\/+/g;function Os(e,t){return typeof e=="object"&&e!==null&&e.key!=null?N2(""+e.key):t.toString(36)}function Y2(e){switch(e.status){case"fulfilled":return e.value;case"rejected":throw e.reason;default:switch(typeof e.status=="string"?e.then(Es,Es):(e.status="pending",e.then(function(t){e.status==="pending"&&(e.status="fulfilled",e.value=t)},function(t){e.status==="pending"&&(e.status="rejected",e.reason=t)})),e.status){case"fulfilled":return e.value;case"rejected":throw e.reason}}throw e}function sl(e,t,a,o,l){var i=typeof e;(i==="undefined"||i==="boolean")&&(e=null);var r=!1;if(e===null)r=!0;else switch(i){case"bigint":case"string":case"number":r=!0;break;case"object":switch(e.$$typeof){case Us:case A2:r=!0;break;case Um:return r=e._init,sl(r(e._payload),t,a,o,l)}}if(r)return l=l(e),r=o===""?"."+Os(e,0):o,zm(l)?(a="",r!=null&&(a=r.replace(Om,"$&/")+"/"),sl(l,t,a,"",function(u){return u})):l!=null&&(Rs(l)&&(l=V2(l,a+(l.key==null||e&&e.key===l.key?"":(""+l.key).replace(Om,"$&/")+"/")+r)),t.push(l)),1;r=0;var n=o===""?".":o+":";if(zm(e))for(var s=0;s<e.length;s++)o=e[s],i=n+Os(o,s),r+=sl(o,t,a,i,l);else if(s=R2(e),typeof s=="function")for(e=s.call(e),s=0;!(o=e.next()).done;)o=o.value,i=n+Os(o,s++),r+=sl(o,t,a,i,l);else if(i==="object"){if(typeof e.then=="function")return sl(Y2(e),t,a,o,l);throw t=String(e),Error("Objects are not valid as a React child (found: "+(t==="[object Object]"?"object with keys {"+Object.keys(e).join(", ")+"}":t)+"). If you meant to render a collection of children, use an array instead.")}return r}function Mr(e,t,a){if(e==null)return e;var o=[],l=0;return sl(e,o,"","",function(i){return t.call(a,i,l++)}),o}function G2(e){if(e._status===-1){var t=e._result,a=t();a.then(function(o){(e._status===0||e._status===-1)&&(e._status=1,e._result=o,a.status===void 0&&(a.status="fulfilled",a.value=o))},function(o){(e._status===0||e._status===-1)&&(e._status=2,e._result=o,a.status===void 0&&(a.status="rejected",a.reason=o))}),e._status===-1&&(e._status=0,e._result=a)}if(e._status===1)return e._result.default;throw e._result}var Em=typeof reportError=="function"?reportError:function(e){if(typeof window=="object"&&typeof window.ErrorEvent=="function"){var t=new window.ErrorEvent("error",{bubbles:!0,cancelable:!0,message:typeof e=="object"&&e!==null&&typeof e.message=="string"?String(e.message):String(e),error:e});if(!window.dispatchEvent(t))return}else if(typeof process=="object"&&typeof process.emit=="function"){process.emit("uncaughtException",e);return}console.error(e)};function Nm(e){var t=ge.T,a={};a.types=t!==null?t.types:null,ge.T=a;try{var o=e(),l=ge.S;l!==null&&l(a,o),typeof o=="object"&&o!==null&&typeof o.then=="function"&&o.then(Es,Em)}catch(i){Em(i)}finally{t!==null&&a.types!==null&&(t.types=a.types),ge.T=t}}function Ym(e){var t=ge.T;if(t!==null){var a=t.types;a===null?t.types=[e]:a.indexOf(e)===-1&&a.push(e)}else Nm(Ym.bind(null,e))}var H2={map:Mr,forEach:function(e,t,a){Mr(e,function(){t.apply(this,arguments)},a)},count:function(e){var t=0;return Mr(e,function(){t++}),t},toArray:function(e){return Mr(e,function(t){return t})||[]},only:function(e){if(!Rs(e))throw Error("React.Children.only expected to receive a single React element child.");return e}};H.Activity=M2;H.Children=H2;H.Component=ul;H.Fragment=C2;H.Profiler=B2;H.PureComponent=Ts;H.StrictMode=w2;H.Suspense=U2;H.ViewTransition=D2;H.__CLIENT_INTERNALS_DO_NOT_USE_OR_WARN_USERS_THEY_CANNOT_UPGRADE=ge;H.__COMPILER_RUNTIME={__proto__:null,c:function(e){return ge.H.useMemoCache(e)}};H.addTransitionType=Ym;H.cache=function(e){return function(){return e.apply(null,arguments)}};H.cacheSignal=function(){return null};H.cloneElement=function(e,t,a){if(e==null)throw Error("The argument must be a React element, but you passed "+e+".");var o=Mm({},e.props),l=e.key;if(t!=null)for(i in t.key!==void 0&&(l=""+t.key),t)!Vm.call(t,i)||i==="key"||i==="__self"||i==="__source"||i==="ref"&&t.ref===void 0||(o[i]=t[i]);var i=arguments.length-2;if(i===1)o.children=a;else if(1<i){for(var r=Array(i),n=0;n<i;n++)r[n]=arguments[n+2];o.children=r}return Ds(e.type,l,o)};H.createContext=function(e){return e={$$typeof:O2,_currentValue:e,_currentValue2:e,_threadCount:0,Provider:null,Consumer:null},e.Provider=e,e.Consumer={$$typeof:z2,_context:e},e};H.createElement=function(e,t,a){var o,l={},i=null;if(t!=null)for(o in t.key!==void 0&&(i=""+t.key),t)Vm.call(t,o)&&o!=="key"&&o!=="__self"&&o!=="__source"&&(l[o]=t[o]);var r=arguments.length-2;if(r===1)l.children=a;else if(1<r){for(var n=Array(r),s=0;s<r;s++)n[s]=arguments[s+2];l.children=n}if(e&&e.defaultProps)for(o in r=e.defaultProps,r)l[o]===void 0&&(l[o]=r[o]);return Ds(e,i,l)};H.createRef=function(){return{current:null}};H.forwardRef=function(e){return{$$typeof:E2,render:e}};H.isValidElement=Rs;H.lazy=function(e){return{$$typeof:Um,_payload:{_status:-1,_result:e},_init:G2}};H.memo=function(e,t){return{$$typeof:T2,type:e,compare:t===void 0?null:t}};H.startTransition=Nm;H.unstable_useCacheRefresh=function(){return ge.H.useCacheRefresh()};H.use=function(e){return ge.H.use(e)};H.useActionState=function(e,t,a){return ge.H.useActionState(e,t,a)};H.useCallback=function(e,t){return ge.H.useCallback(e,t)};H.useContext=function(e){return ge.H.useContext(e)};H.useDebugValue=function(){};H.useDeferredValue=function(e,t){return ge.H.useDeferredValue(e,t)};H.useEffect=function(e,t){return ge.H.useEffect(e,t)};H.useEffectEvent=function(e){return ge.H.useEffectEvent(e)};H.useId=function(){return ge.H.useId()};H.useImperativeHandle=function(e,t,a){return ge.H.useImperativeHandle(e,t,a)};H.useInsertionEffect=function(e,t){return ge.H.useInsertionEffect(e,t)};H.useLayoutEffect=function(e,t){return ge.H.useLayoutEffect(e,t)};H.useMemo=function(e,t){return ge.H.useMemo(e,t)};H.useOptimistic=function(e,t){return ge.H.useOptimistic(e,t)};H.useReducer=function(e,t,a){return ge.H.useReducer(e,t,a)};H.useRef=function(e){return ge.H.useRef(e)};H.useState=function(e){return ge.H.useState(e)};H.useSyncExternalStore=function(e,t,a){return ge.H.useSyncExternalStore(e,t,a)};H.useTransition=function(){return ge.H.useTransition()};H.version="19.3.1"});var I=ha((e5,Hm)=>{"use strict";Hm.exports=Gm()});var jm=ha(Gr=>{"use strict";var $2=Symbol.for("react.transitional.element"),e_=Symbol.for("react.fragment");function Im(e,t,a){var o=null;if(a!==void 0&&(o=""+a),t.key!==void 0&&(o=""+t.key),"key"in t){a={};for(var l in t)l!=="key"&&(a[l]=t[l])}else a=t;return t=a.ref,{$$typeof:$2,type:e,key:o,ref:t!==void 0?t:null,props:a}}Gr.Fragment=e_;Gr.jsx=Im;Gr.jsxs=Im});var W=ha(($A,Km)=>{"use strict";Km.exports=jm()});var h0=ha(Ce=>{"use strict";function Mu(e,t){var a=e.length;e.push(t);e:for(;0<a;){var o=a-1>>>1,l=e[o];if(0<Hr(l,t))e[o]=t,e[a]=l,a=o;else break e}}function _a(e){return e.length===0?null:e[0]}function kr(e){if(e.length===0)return null;var t=e[0],a=e.pop();if(a!==t){e[0]=a;e:for(var o=0,l=e.length,i=l>>>1;o<i;){var r=2*(o+1)-1,n=e[r],s=r+1,u=e[s];if(0>Hr(n,a))s<l&&0>Hr(u,n)?(e[o]=u,e[s]=a,o=s):(e[o]=n,e[r]=a,o=r);else if(s<l&&0>Hr(u,a))e[o]=u,e[s]=a,o=s;else break e}}return t}function Hr(e,t){var a=e.sortIndex-t.sortIndex;return a!==0?a:e.id-t.id}Ce.unstable_now=void 0;typeof performance=="object"&&typeof performance.now=="function"?(n0=performance,Ce.unstable_now=function(){return n0.now()}):(Eu=Date,s0=Eu.now(),Ce.unstable_now=function(){return Eu.now()-s0});var n0,Eu,s0,Va=[],eo=[],Xx=1,ea=null,Ct=3,Du=!1,Ei=!1,Ui=!1,Ru=!1,c0=typeof setTimeout=="function"?setTimeout:null,m0=typeof clearTimeout=="function"?clearTimeout:null,u0=typeof setImmediate<"u"?setImmediate:null;function Fr(e){for(var t=_a(eo);t!==null;){if(t.callback===null)kr(eo);else if(t.startTime<=e)kr(eo),t.sortIndex=t.expirationTime,Mu(Va,t);else break;t=_a(eo)}}function Vu(e){if(Ui=!1,Fr(e),!Ei)if(_a(Va)!==null)Ei=!0,bl||(bl=!0,Sl());else{var t=_a(eo);t!==null&&Nu(Vu,t.startTime-e)}}var bl=!1,Ti=-1,d0=5,p0=-1;function g0(){return Ru?!0:!(Ce.unstable_now()-p0<d0)}function Uu(){if(Ru=!1,bl){var e=Ce.unstable_now();p0=e;var t=!0;try{e:{Ei=!1,Ui&&(Ui=!1,m0(Ti),Ti=-1),Du=!0;var a=Ct;try{t:{for(Fr(e),ea=_a(Va);ea!==null&&!(ea.expirationTime>e&&g0());){var o=ea.callback;if(typeof o=="function"){ea.callback=null,Ct=ea.priorityLevel;var l=o(ea.expirationTime<=e);if(e=Ce.unstable_now(),typeof l=="function"){ea.callback=l,Fr(e),t=!0;break t}ea===_a(Va)&&kr(Va),Fr(e)}else kr(Va);ea=_a(Va)}if(ea!==null)t=!0;else{var i=_a(eo);i!==null&&Nu(Vu,i.startTime-e),t=!1}}break e}finally{ea=null,Ct=a,Du=!1}t=void 0}}finally{t?Sl():bl=!1}}}var Sl;typeof u0=="function"?Sl=function(){u0(Uu)}:typeof MessageChannel<"u"?(Tu=new MessageChannel,f0=Tu.port2,Tu.port1.onmessage=Uu,Sl=function(){f0.postMessage(null)}):Sl=function(){c0(Uu,0)};var Tu,f0;function Nu(e,t){Ti=c0(function(){e(Ce.unstable_now())},t)}Ce.unstable_IdlePriority=5;Ce.unstable_ImmediatePriority=1;Ce.unstable_LowPriority=4;Ce.unstable_NormalPriority=3;Ce.unstable_Profiling=null;Ce.unstable_UserBlockingPriority=2;Ce.unstable_cancelCallback=function(e){e.callback=null};Ce.unstable_forceFrameRate=function(e){0>e||125<e?console.error("forceFrameRate takes a positive int between 0 and 125, forcing frame rates higher than 125 fps is not supported"):d0=0<e?Math.floor(1e3/e):5};Ce.unstable_getCurrentPriorityLevel=function(){return Ct};Ce.unstable_next=function(e){switch(Ct){case 1:case 2:case 3:var t=3;break;default:t=Ct}var a=Ct;Ct=t;try{return e()}finally{Ct=a}};Ce.unstable_requestPaint=function(){Ru=!0};Ce.unstable_runWithPriority=function(e,t){switch(e){case 1:case 2:case 3:case 4:case 5:break;default:e=3}var a=Ct;Ct=e;try{return t()}finally{Ct=a}};Ce.unstable_scheduleCallback=function(e,t,a){var o=Ce.unstable_now();switch(typeof a=="object"&&a!==null?(a=a.delay,a=typeof a=="number"&&0<a?o+a:o):a=o,e){case 1:var l=-1;break;case 2:l=250;break;case 5:l=1073741823;break;case 4:l=1e4;break;default:l=5e3}return l=a+l,e={id:Xx++,callback:t,priorityLevel:e,startTime:a,expirationTime:l,sortIndex:-1},a>o?(e.sortIndex=a,Mu(eo,e),_a(Va)===null&&e===_a(eo)&&(Ui?(m0(Ti),Ti=-1):Ui=!0,Nu(Vu,a-o))):(e.sortIndex=l,Mu(Va,e),Ei||Du||(Ei=!0,bl||(bl=!0,Sl()))),e};Ce.unstable_shouldYield=g0;Ce.unstable_wrapCallback=function(e){var t=Ct;return function(){var a=Ct;Ct=t;try{return e.apply(this,arguments)}finally{Ct=a}}}});var _0=ha((lw,v0)=>{"use strict";v0.exports=h0()});var S0=ha(wt=>{"use strict";var Lx=I();function y0(e){var t="https://react.dev/errors/"+e;if(1<arguments.length){t+="?args[]="+encodeURIComponent(arguments[1]);for(var a=2;a<arguments.length;a++)t+="&args[]="+encodeURIComponent(arguments[a])}return"Minified React error #"+e+"; visit "+t+" for the full message or use the non-minified dev environment for full errors and additional helpful warnings."}function to(){}var Ut={d:{f:to,r:function(){throw Error(y0(522))},D:to,C:to,L:to,m:to,X:to,S:to,M:to},p:0,findDOMNode:null},Ix=Symbol.for("react.portal"),jx=Symbol.for("react.recoverable"),x0=Symbol.for("react.optimistic_key");function Kx(e,t,a){var o=3<arguments.length&&arguments[3]!==void 0?arguments[3]:null;return{$$typeof:Ix,key:o==null?null:o===x0?x0:""+o,children:e,containerInfo:t,implementation:a}}var Mi=Lx.__CLIENT_INTERNALS_DO_NOT_USE_OR_WARN_USERS_THEY_CANNOT_UPGRADE;function Qr(e,t){if(e==="font")return"";if(typeof t=="string")return t==="use-credentials"?t:""}wt.__DOM_INTERNALS_DO_NOT_USE_OR_WARN_USERS_THEY_CANNOT_UPGRADE=Ut;wt.browser=function(e){return{$$typeof:jx,_reason:e}};wt.createPortal=function(e,t){var a=2<arguments.length&&arguments[2]!==void 0?arguments[2]:null;if(!t||t.nodeType!==1&&t.nodeType!==9&&t.nodeType!==11)throw Error(y0(299));return Kx(e,t,null,a)};wt.flushSync=function(e){var t=Mi.T,a=Ut.p;try{if(Mi.T=null,Ut.p=2,e)return e()}finally{Mi.T=t,Ut.p=a,Ut.d.f()}};wt.preconnect=function(e,t){typeof e=="string"&&(t?(t=t.crossOrigin,t=typeof t=="string"?t==="use-credentials"?t:"":void 0):t=null,Ut.d.C(e,t))};wt.prefetchDNS=function(e){typeof e=="string"&&Ut.d.D(e)};wt.preinit=function(e,t){if(typeof e=="string"&&t&&typeof t.as=="string"){var a=t.as,o=Qr(a,t.crossOrigin),l=typeof t.integrity=="string"?t.integrity:void 0,i=typeof t.fetchPriority=="string"?t.fetchPriority:void 0;a==="style"?Ut.d.S(e,typeof t.precedence=="string"?t.precedence:void 0,{crossOrigin:o,integrity:l,fetchPriority:i}):a==="script"&&Ut.d.X(e,{crossOrigin:o,integrity:l,fetchPriority:i,nonce:typeof t.nonce=="string"?t.nonce:void 0})}};wt.preinitModule=function(e,t){if(typeof e=="string")if(typeof t=="object"&&t!==null){if(t.as==null||t.as==="script"){var a=Qr(t.as,t.crossOrigin);Ut.d.M(e,{crossOrigin:a,integrity:typeof t.integrity=="string"?t.integrity:void 0,nonce:typeof t.nonce=="string"?t.nonce:void 0,fetchPriority:typeof t.fetchPriority=="string"?t.fetchPriority:void 0})}}else t==null&&Ut.d.M(e)};wt.preload=function(e,t){if(typeof e=="string"&&typeof t=="object"&&t!==null&&typeof t.as=="string"){var a=t.as,o=Qr(a,t.crossOrigin);Ut.d.L(e,a,{crossOrigin:o,integrity:typeof t.integrity=="string"?t.integrity:void 0,nonce:typeof t.nonce=="string"?t.nonce:void 0,type:typeof t.type=="string"?t.type:void 0,fetchPriority:typeof t.fetchPriority=="string"?t.fetchPriority:void 0,referrerPolicy:typeof t.referrerPolicy=="string"?t.referrerPolicy:void 0,imageSrcSet:typeof t.imageSrcSet=="string"?t.imageSrcSet:void 0,imageSizes:typeof t.imageSizes=="string"?t.imageSizes:void 0,media:typeof t.media=="string"?t.media:void 0})}};wt.preloadModule=function(e,t){if(typeof e=="string")if(t){var a=Qr(t.as,t.crossOrigin);Ut.d.m(e,{as:typeof t.as=="string"&&t.as!=="script"?t.as:void 0,crossOrigin:a,integrity:typeof t.integrity=="string"?t.integrity:void 0,nonce:typeof t.nonce=="string"?t.nonce:void 0,fetchPriority:typeof t.fetchPriority=="string"?t.fetchPriority:void 0})}else Ut.d.m(e)};wt.requestFormReset=function(e){Ut.d.r(e)};wt.unstable_batchedUpdates=function(e,t){return e(t)};wt.useFormState=function(e,t,a){return Mi.H.useFormState(e,t,a)};wt.useFormStatus=function(){return Mi.H.useHostTransitionStatus()};wt.version="19.3.1"});var C0=ha((rw,A0)=>{"use strict";function b0(){if(!(typeof __REACT_DEVTOOLS_GLOBAL_HOOK__>"u"||typeof __REACT_DEVTOOLS_GLOBAL_HOOK__.checkDCE!="function"))try{__REACT_DEVTOOLS_GLOBAL_HOOK__.checkDCE(b0)}catch(e){console.error(e)}}b0(),A0.exports=S0()});var f2=ha(Cs=>{"use strict";var at=_0(),uh=I(),Zx=C0();function A(e){var t="https://react.dev/errors/"+e;if(1<arguments.length){t+="?args[]="+encodeURIComponent(arguments[1]);for(var a=2;a<arguments.length;a++)t+="&args[]="+encodeURIComponent(arguments[a])}return"Minified React error #"+e+"; visit "+t+" for the full message or use the non-minified dev environment for full errors and additional helpful warnings."}function fh(e){return!(!e||e.nodeType!==1&&e.nodeType!==9&&e.nodeType!==11)}function xr(e){for(var t=e,a=t;a&&!a.alternate;)t=a,(t.flags&4098)!==0&&(e=t.return),a=t.return;for(;t.return;)t=t.return;return t.tag===3?e:null}function ch(e){if(e.tag===13){var t=e.memoizedState;if(t===null&&(e=e.alternate,e!==null&&(t=e.memoizedState)),t!==null)return t.dehydrated}return null}function mh(e){if(e.tag===31){var t=e.memoizedState;if(t===null&&(e=e.alternate,e!==null&&(t=e.memoizedState)),t!==null)return t.dehydrated}return null}function w0(e){if(xr(e)!==e)throw Error(A(188))}function Px(e){var t=e.alternate;if(!t){if(t=xr(e),t===null)throw Error(A(188));return t!==e?null:e}for(var a=e,o=t;;){var l=a.return;if(l===null)break;var i=l.alternate;if(i===null){if(o=l.return,o!==null){a=o;continue}break}if(l.child===i.child){for(i=l.child;i;){if(i===a)return w0(l),e;if(i===o)return w0(l),t;i=i.sibling}throw Error(A(188))}if(a.return!==o.return)a=l,o=i;else{for(var r=!1,n=l.child;n;){if(n===a){r=!0,a=l,o=i;break}if(n===o){r=!0,o=l,a=i;break}n=n.sibling}if(!r){for(n=i.child;n;){if(n===a){r=!0,a=i,o=l;break}if(n===o){r=!0,o=i,a=l;break}n=n.sibling}if(!r)throw Error(A(189))}}if(a.alternate!==o)throw Error(A(190))}if(a.tag!==3)throw Error(A(188));return a.stateNode.current===a?e:t}function dh(e){var t=e.tag;if(t===5||t===26||t===27||t===6)return e;for(e=e.child;e!==null;){if(t=dh(e),t!==null)return t;e=e.sibling}return null}function Ft(e,t,a,o,l,i){for(;e!==null;){if((e.tag===5||e.tag===27||e.tag===6)&&a(e,o,l,i)||(e.tag!==22||e.memoizedState===null)&&(t||e.tag!==5&&e.tag!==27)&&Ft(e.child,t,a,o,l,i))return!0;e=e.sibling}return!1}function tl(e){for(e=e.return;e!==null;){if(e.tag===3||e.tag===5||e.tag===27)return e;e=e.return}return null}function B0(e){var t=!1;for(e=e.return;e!==null&&(e.tag===4&&(t=!0),!(e.tag===3||e.tag===5||e.tag===27));)e=e.return;return t}function ph(e){var t=[null,null],a=tl(e);return a===null||gh(t,e,a.child,{foundSelf:!1}),t}function gh(e,t,a,o){for(;a!==null;){if(a===t)o.foundSelf=!0;else if(a.tag===5||a.tag===27||a.tag===6){if(o.foundSelf)return e[1]=a,!0;e[0]=a}else if((a.tag!==22||a.memoizedState===null)&&gh(e,t,a.child,o))return!0;a=a.sibling}return!1}function tt(e){switch(e.tag){case 5:case 27:case 6:return e.stateNode;case 3:return e.stateNode.containerInfo;default:throw Error(A(559))}}var El=null,gf=null;function Wx(e,t,a){return e===a?!0:e===t?(El=e,!0):!1}function Jx(e,t,a){return e===a?(gf=e,!1):e===t?(gf!==null&&(El=e),!0):!1}function z0(e){if(e===null)return null;do e=e===null?null:e.return;while(e&&e.tag!==5&&e.tag!==27&&e.tag!==3);return e||null}function hf(e,t,a){for(var o=0,l=e;l;l=a(l))o++;l=0;for(var i=t;i;i=a(i))l++;for(;0<o-l;)e=a(e),o--;for(;0<l-o;)t=a(t),l--;for(;o--;){if(e===t||t!==null&&e===t.alternate)return e;e=a(e),t=a(t)}return null}var ce=Object.assign,$x=Symbol.for("react.element"),qr=Symbol.for("react.transitional.element"),Hi=Symbol.for("react.portal"),Ul=Symbol.for("react.fragment"),hh=Symbol.for("react.strict_mode"),vf=Symbol.for("react.profiler"),vh=Symbol.for("react.consumer"),Ca=Symbol.for("react.context"),Bc=Symbol.for("react.forward_ref"),_f=Symbol.for("react.suspense"),xf=Symbol.for("react.suspense_list"),zc=Symbol.for("react.memo"),io=Symbol.for("react.lazy"),yf=Symbol.for("react.activity"),ey=Symbol.for("react.legacy_hidden"),ty=Symbol.for("react.memo_cache_sentinel"),Sf=Symbol.for("react.view_transition"),ay=Symbol.for("react.recoverable"),O0=Symbol.iterator;function Di(e){return e===null||typeof e!="object"?null:(e=O0&&e[O0]||e["@@iterator"],typeof e=="function"?e:null)}var oy=Symbol.for("react.client.reference");function bf(e){if(e==null)return null;if(typeof e=="function")return e.$$typeof===oy?null:e.displayName||e.name||null;if(typeof e=="string")return e;switch(e){case Ul:return"Fragment";case vf:return"Profiler";case hh:return"StrictMode";case _f:return"Suspense";case xf:return"SuspenseList";case yf:return"Activity";case Sf:return"ViewTransition"}if(typeof e=="object")switch(e.$$typeof){case Hi:return"Portal";case Ca:return e.displayName||"Context";case vh:return(e._context.displayName||"Context")+".Consumer";case Bc:var t=e.render;return e=e.displayName,e||(e=t.displayName||t.name||"",e=e!==""?"ForwardRef("+e+")":"ForwardRef"),e;case zc:return t=e.displayName||null,t!==null?t:bf(e.type)||"Memo";case io:t=e._payload,e=e._init;try{return bf(e(t))}catch{}}return null}var Fi=Array.isArray,N=uh.__CLIENT_INTERNALS_DO_NOT_USE_OR_WARN_USERS_THEY_CANNOT_UPGRADE,ae=Zx.__DOM_INTERNALS_DO_NOT_USE_OR_WARN_USERS_THEY_CANNOT_UPGRADE,Qo={pending:!1,data:null,method:null,action:null},Af=[],Tl=-1;function Ta(e){return{current:e}}function vt(e){0>Tl||(e.current=Af[Tl],Af[Tl]=null,Tl--)}function _e(e,t){Tl++,Af[Tl]=e.current,e.current=t}var Oa=Ta(null),or=Ta(null),go=Ta(null),Un=Ta(null);function Tn(e,t){switch(_e(go,t),_e(or,e),_e(Oa,null),t.nodeType){case 9:case 11:e=(e=t.documentElement)&&(e=e.namespaceURI)?Qg(e):0;break;default:if(e=t.tagName,t=t.namespaceURI)t=Qg(t),e=H1(t,e);else switch(e){case"svg":e=1;break;case"math":e=2;break;default:e=0}}vt(Oa),_e(Oa,e)}function Wl(){vt(Oa),vt(or),vt(go)}function Cf(e){var t=e.memoizedState;t!==null&&(ni._currentValue=t.memoizedState,_e(Un,e)),t=Oa.current;var a=H1(t,e.type);t!==a&&(_e(or,e),_e(Oa,a))}function Mn(e){or.current===e&&(vt(Oa),vt(or)),Un.current===e&&(vt(Un),ni._currentValue=Qo)}var Yu,E0;function oo(e){if(Yu===void 0)try{throw Error()}catch(a){var t=a.stack.trim().match(/\n( *(at )?)/);Yu=t&&t[1]||"",E0=-1<a.stack.indexOf(`
    at`)?" (<anonymous>)":-1<a.stack.indexOf("@")?"@unknown:0:0":""}return`
`+Yu+e+E0}var Gu=!1;function Hu(e,t){if(!e||Gu)return"";Gu=!0;var a=Error.prepareStackTrace;Error.prepareStackTrace=void 0;try{var o={DetermineComponentFrameRoot:function(){try{if(t){var p=function(){throw Error()};if(Object.defineProperty(p.prototype,"props",{set:function(){throw Error()}}),typeof Reflect=="object"&&Reflect.construct){try{Reflect.construct(p,[])}catch(y){var c=y}Reflect.construct(e,[],p)}else{try{p.call()}catch(y){c=y}p=!1;try{var h=Object.getOwnPropertyDescriptor(e.prototype,"props");Object.defineProperty(e.prototype,"props",{configurable:!0,set:function(){throw Error()}}),p=!0,new e}finally{p&&(h!==void 0?Object.defineProperty(e.prototype,"props",h):delete e.prototype.props)}}}else{try{throw Error()}catch(y){c=y}(p=e())&&typeof p.catch=="function"&&p.catch(function(){})}}catch(y){if(y&&c&&typeof y.stack=="string")return[y.stack,c.stack]}return[null,null]}};o.DetermineComponentFrameRoot.displayName="DetermineComponentFrameRoot";var l=Object.getOwnPropertyDescriptor(o.DetermineComponentFrameRoot,"name");l&&l.configurable&&Object.defineProperty(o.DetermineComponentFrameRoot,"name",{value:"DetermineComponentFrameRoot"});var i=o.DetermineComponentFrameRoot(),r=i[0],n=i[1];if(r&&n){var s=r.split(`
`),u=n.split(`
`);for(l=o=0;o<s.length&&!s[o].includes("DetermineComponentFrameRoot");)o++;for(;l<u.length&&!u[l].includes("DetermineComponentFrameRoot");)l++;if(o===s.length||l===u.length)for(o=s.length-1,l=u.length-1;1<=o&&0<=l&&s[o]!==u[l];)l--;for(;1<=o&&0<=l;o--,l--)if(s[o]!==u[l]){if(o!==1||l!==1)do if(o--,l--,0>l||s[o]!==u[l]){var d=`
`+s[o].replace(" at new "," at ");return e.displayName&&d.includes("<anonymous>")&&(d=d.replace("<anonymous>",e.displayName)),d}while(1<=o&&0<=l);break}}}finally{Gu=!1,Error.prepareStackTrace=a}return(a=e?e.displayName||e.name:"")?oo(a):""}function ly(e,t){switch(e.tag){case 26:case 27:case 5:return oo(e.type);case 16:return oo("Lazy");case 13:return e.child!==t&&t!==null?oo("Suspense Fallback"):oo("Suspense");case 19:return oo("SuspenseList");case 0:case 15:return Hu(e.type,!1);case 11:return Hu(e.type.render,!1);case 1:return Hu(e.type,!0);case 31:return oo("Activity");case 30:return oo("ViewTransition");default:return""}}function U0(e){try{var t="",a=null;do t+=ly(e,a),a=e,e=e.return;while(e);return t}catch(o){return`
Error generating stack: `+o.message+`
`+o.stack}}var wf=Object.prototype.hasOwnProperty,Oc=at.unstable_scheduleCallback,Fu=at.unstable_cancelCallback,iy=at.unstable_shouldYield,ry=at.unstable_requestPaint,jt=at.unstable_now,ny=at.unstable_getCurrentPriorityLevel,_h=at.unstable_ImmediatePriority,xh=at.unstable_UserBlockingPriority,Dn=at.unstable_NormalPriority,sy=at.unstable_LowPriority,yh=at.unstable_IdlePriority,uy=at.log,fy=at.unstable_setDisableYieldValue,yr=null,Kt=null;function so(e){if(typeof uy=="function"&&fy(e),Kt&&typeof Kt.setStrictMode=="function")try{Kt.setStrictMode(yr,e)}catch{}}var Zt=Math.clz32?Math.clz32:dy,cy=Math.log,my=Math.LN2;function dy(e){return e>>>=0,e===0?32:31-(cy(e)/my|0)|0}var Xr=256,Lr=262144,Ir=4194304;function Yo(e){var t=e&42;if(t!==0)return t;switch(e&-e){case 1:return 1;case 2:return 2;case 4:return 4;case 8:return 8;case 16:return 16;case 32:return 32;case 64:return 64;case 128:return 128;case 256:case 512:case 1024:case 2048:case 4096:case 8192:case 16384:case 32768:case 65536:case 131072:return e&-e;case 262144:case 524288:case 1048576:case 2097152:return e&3932160;case 4194304:case 8388608:case 16777216:case 33554432:return e&62914560;case 67108864:return 67108864;case 134217728:return 134217728;case 268435456:return 268435456;case 536870912:return 536870912;case 1073741824:return 0;default:return e}}function is(e,t,a){var o=e.pendingLanes;if(o===0)return 0;var l=0,i=e.suspendedLanes,r=e.pingedLanes;e=e.warmLanes;var n=o&134217727;return n!==0?(o=n&~i,o!==0?l=Yo(o):(r&=n,r!==0?l=Yo(r):a||(a=n&~e,a!==0&&(l=Yo(a))))):(n=o&~i,n!==0?l=Yo(n):r!==0?l=Yo(r):a||(a=o&~e,a!==0&&(l=Yo(a)))),l===0?0:t!==0&&t!==l&&(t&i)===0&&(i=l&-l,a=t&-t,i>=a||i===32&&(a&4194048)!==0)?t:l}function Sr(e,t){return(e.pendingLanes&~(e.suspendedLanes&~e.pingedLanes)&t)===0}function Sh(e,t){(t&8)!==0&&(t|=t&32);var a=e.entangledLanes;if(a!==0)for(e=e.entanglements,a&=t;0<a;){var o=31-Zt(a),l=1<<o;t|=e[o],a&=~l}return t}function py(e,t){switch(e){case 1:case 2:case 4:case 8:case 64:return t+250;case 16:case 32:case 128:case 256:case 512:case 1024:case 2048:case 4096:case 8192:case 16384:case 32768:case 65536:case 131072:case 262144:case 524288:case 1048576:case 2097152:return t+5e3;case 4194304:case 8388608:case 16777216:case 33554432:return-1;case 67108864:case 134217728:case 268435456:case 536870912:case 1073741824:return-1;default:return-1}}function bh(){var e=Ir;return Ir<<=1,(Ir&62914560)===0&&(Ir=4194304),e}function ku(e){for(var t=[],a=0;31>a;a++)t.push(e);return t}function br(e,t){e.pendingLanes|=t,t!==268435456&&(e.suspendedLanes=0,e.pingedLanes=0,e.warmLanes=0)}function gy(e,t,a,o,l,i){var r=e.pendingLanes;e.pendingLanes=a,e.suspendedLanes=0,e.pingedLanes=0,e.warmLanes=0,e.expiredLanes&=a,e.entangledLanes&=a,e.errorRecoveryDisabledLanes&=a,e.shellSuspendCounter=0;var n=e.entanglements,s=e.expirationTimes,u=e.hiddenUpdates;for(a=r&~a;0<a;){var d=31-Zt(a),p=1<<d;n[d]=0,s[d]=-1;var c=u[d];if(c!==null)for(u[d]=null,d=0;d<c.length;d++){var h=c[d];h!==null&&(h.lane&=-536870913)}a&=~p}o!==0&&Ah(e,o,0),i!==0&&l===0&&e.tag!==0&&(e.suspendedLanes|=i&~(r&~t))}function Ah(e,t,a){e.pendingLanes|=t,e.suspendedLanes&=~t;var o=31-Zt(t);e.entangledLanes|=t,e.entanglements[o]=e.entanglements[o]|1073741824|a&261930}function Ch(e,t){var a=e.entangledLanes|=t;for(e=e.entanglements;a;){var o=31-Zt(a),l=1<<o;l&t|e[o]&t&&(e[o]|=t),a&=~l}}function wh(e,t){var a=t&-t;return a=(a&42)!==0?1:Ec(a),(a&(e.suspendedLanes|t))!==0?0:a}function Ec(e){switch(e){case 2:e=1;break;case 8:e=4;break;case 32:e=16;break;case 256:case 512:case 1024:case 2048:case 4096:case 8192:case 16384:case 32768:case 65536:case 131072:case 262144:case 524288:case 1048576:case 2097152:case 4194304:case 8388608:case 16777216:case 33554432:e=128;break;case 268435456:e=134217728;break;default:e=0}return e}function Uc(e){return e&=-e,2<e?8<e?(e&134217727)!==0?32:268435456:8:2}function Bh(){var e=ae.p;return e!==0?e:(e=window.event,e===void 0?32:n2(e.type))}function T0(e,t){var a=ae.p;try{return ae.p=e,t()}finally{ae.p=a}}var Ka=Math.random().toString(36).slice(2),gt="__reactFiber$"+Ka,kt="__reactProps$"+Ka,fi="__reactContainer$"+Ka,M0="__reactEvents$"+Ka,hy="__reactListeners$"+Ka,vy="__reactHandles$"+Ka,D0="__reactResources$"+Ka,Ar="__reactMarker$"+Ka,Rn="__reactLoad$"+Ka;function rs(e){delete e[gt],delete e[kt],delete e[hy],delete e[vy]}function Fo(e){var t;if(t=e[gt])return t;for(var a=e.parentNode;a;){if(t=a[fi]||a[gt]){if(a=t.alternate,t.child!==null||a!==null&&a.child!==null)for(e=Pg(e);e!==null;){if(a=e[gt])return a;e=Pg(e)}return t}e=a,a=e.parentNode}return null}function ci(e){if(e=e[gt]||e[fi]){var t=e.tag;if(t===5||t===6||t===13||t===31||t===26||t===27||t===3)return e}return null}function ki(e){var t=e.tag;if(t===5||t===26||t===27||t===6)return e.stateNode;throw Error(A(33))}function kl(e){var t=e[D0];return t||(t=e[D0]={hoistableStyles:new Map,hoistableScripts:new Map}),t}function ut(e){e[Ar]=!0}function zh(e){e[Rn]=void 0}var Oh=new Set,Eh={};function al(e,t){Jl(e,t),Jl(e+"Capture",t)}function Jl(e,t){for(Eh[e]=t,e=0;e<t.length;e++)Oh.add(t[e])}var _y=RegExp("^[:A-Z_a-z\\u00C0-\\u00D6\\u00D8-\\u00F6\\u00F8-\\u02FF\\u0370-\\u037D\\u037F-\\u1FFF\\u200C-\\u200D\\u2070-\\u218F\\u2C00-\\u2FEF\\u3001-\\uD7FF\\uF900-\\uFDCF\\uFDF0-\\uFFFD][:A-Z_a-z\\u00C0-\\u00D6\\u00D8-\\u00F6\\u00F8-\\u02FF\\u0370-\\u037D\\u037F-\\u1FFF\\u200C-\\u200D\\u2070-\\u218F\\u2C00-\\u2FEF\\u3001-\\uD7FF\\uF900-\\uFDCF\\uFDF0-\\uFFFD\\-.0-9\\u00B7\\u0300-\\u036F\\u203F-\\u2040]*$"),R0={},V0={};function xy(e){return wf.call(V0,e)?!0:wf.call(R0,e)?!1:_y.test(e)?V0[e]=!0:(R0[e]=!0,!1)}var ee=!1;function N0(){var e=ee;return ee=!1,e}function cn(e,t,a){if(xy(t))if(a===null)e.removeAttribute(t);else{switch(typeof a){case"undefined":case"function":case"symbol":e.removeAttribute(t);return;case"boolean":var o=t.toLowerCase().slice(0,5);if(o!=="data-"&&o!=="aria-"){e.removeAttribute(t);return}}e.setAttribute(t,a)}}function jr(e,t,a){if(a===null)e.removeAttribute(t);else{switch(typeof a){case"undefined":case"function":case"symbol":case"boolean":e.removeAttribute(t);return}e.setAttribute(t,a)}}function Na(e,t,a,o){if(o===null)e.removeAttribute(a);else{switch(typeof o){case"undefined":case"function":case"symbol":case"boolean":e.removeAttribute(a);return}e.setAttributeNS(t,a,o)}}function qt(e){switch(typeof e){case"bigint":case"boolean":case"number":case"string":case"undefined":return e;case"object":return e;default:return""}}function Uh(e){var t=e.type;return(e=e.nodeName)&&e.toLowerCase()==="input"&&(t==="checkbox"||t==="radio")}function yy(e,t,a){var o=Object.getOwnPropertyDescriptor(e.constructor.prototype,t);if(!e.hasOwnProperty(t)&&typeof o<"u"&&typeof o.get=="function"&&typeof o.set=="function"){var l=o.get,i=o.set;return Object.defineProperty(e,t,{configurable:!0,get:function(){return l.call(this)},set:function(r){a=""+r,i.call(this,r)}}),Object.defineProperty(e,t,{enumerable:o.enumerable}),{getValue:function(){return a},setValue:function(r){a=""+r},stopTracking:function(){e._valueTracker=null,delete e[t]}}}}function Bf(e){if(!e._valueTracker){var t=Uh(e)?"checked":"value";e._valueTracker=yy(e,t,""+e[t])}}function Th(e){if(!e)return!1;var t=e._valueTracker;if(!t)return!0;var a=t.getValue(),o="";return e&&(o=Uh(e)?e.checked?"true":"false":e.value),e=o,e!==a?(t.setValue(e),!0):!1}var Sy=/[\n"\\]/g;function ia(e){return e.replace(Sy,function(t){return"\\"+t.charCodeAt(0).toString(16)+" "})}function zf(e,t,a,o,l,i,r,n){e.name="",r!=null&&typeof r!="function"&&typeof r!="symbol"&&typeof r!="boolean"?e.type=r:e.removeAttribute("type"),t!=null?r==="number"?(t===0&&e.value===""||e.value!=t)&&(e.value=""+qt(t)):e.value!==""+qt(t)&&(e.value=""+qt(t)):r!=="submit"&&r!=="reset"||e.removeAttribute("value"),t!=null?r==="number"&&e.value==t?Qu(e,qt(e.value)):Qu(e,qt(t)):a!=null?Qu(e,qt(a)):o!=null&&e.removeAttribute("value"),l==null&&i!=null&&(e.defaultChecked=!!i),l!=null&&(e.checked=l&&typeof l!="function"&&typeof l!="symbol"),n!=null&&typeof n!="function"&&typeof n!="symbol"&&typeof n!="boolean"?e.name=""+qt(n):e.removeAttribute("name")}function Mh(e,t,a,o,l,i,r,n){if(i!=null&&typeof i!="function"&&typeof i!="symbol"&&typeof i!="boolean"&&(e.type=i),t!=null||a!=null){if(!(i!=="submit"&&i!=="reset"||t!=null)){Bf(e);return}a=a!=null?""+qt(a):"",t=t!=null?""+qt(t):a,n||t===e.value||(e.value=t),e.defaultValue=t}o=o??l,o=typeof o!="function"&&typeof o!="symbol"&&!!o,e.checked=n?e.checked:!!o,e.defaultChecked=!!o,r!=null&&typeof r!="function"&&typeof r!="symbol"&&typeof r!="boolean"&&(e.name=r),Bf(e)}function Qu(e,t){e.defaultValue!==""+t&&(e.defaultValue=""+t)}function Ql(e,t,a,o){if(e=e.options,t){t={};for(var l=0;l<a.length;l++)t["$"+a[l]]=!0;for(a=0;a<e.length;a++)l=t.hasOwnProperty("$"+e[a].value),e[a].selected!==l&&(e[a].selected=l),l&&o&&(e[a].defaultSelected=!0)}else{for(a=""+qt(a),t=null,l=0;l<e.length;l++){if(e[l].value===a){e[l].selected=!0,o&&(e[l].defaultSelected=!0);return}t!==null||e[l].disabled||(t=e[l])}t!==null&&(t.selected=!0)}}function Dh(e,t,a){if(t!=null&&(t=""+qt(t),t!==e.value&&(e.value=t),a==null)){e.defaultValue!==t&&(e.defaultValue=t);return}e.defaultValue=a!=null?""+qt(a):""}function Rh(e,t,a,o){if(t==null){if(o!=null){if(a!=null)throw Error(A(92));if(Fi(o)){if(1<o.length)throw Error(A(93));o=o[0]}a=o}a==null&&(a=""),t=a}a=qt(t),e.defaultValue=a,o=e.textContent,o===a&&o!==""&&o!==null&&(e.value=o),Bf(e)}function $l(e,t){if(t){var a=e.firstChild;if(a&&a===e.lastChild&&a.nodeType===3){a.nodeValue=t;return}}e.textContent=t}var by=new Set("animationIterationCount aspectRatio borderImageOutset borderImageSlice borderImageWidth boxFlex boxFlexGroup boxOrdinalGroup columnCount columns flex flexGrow flexPositive flexShrink flexNegative flexOrder gridArea gridRow gridRowEnd gridRowSpan gridRowStart gridColumn gridColumnEnd gridColumnSpan gridColumnStart fontWeight lineClamp lineHeight opacity order orphans scale tabSize widows zIndex zoom fillOpacity floodOpacity stopOpacity strokeDasharray strokeDashoffset strokeMiterlimit strokeOpacity strokeWidth MozAnimationIterationCount MozBoxFlex MozBoxFlexGroup MozLineClamp msAnimationIterationCount msFlex msZoom msFlexGrow msFlexNegative msFlexOrder msFlexPositive msFlexShrink msGridColumn msGridColumnSpan msGridRow msGridRowSpan WebkitAnimationIterationCount WebkitBoxFlex WebKitBoxFlexGroup WebkitBoxOrdinalGroup WebkitColumnCount WebkitColumns WebkitFlex WebkitFlexGrow WebkitFlexPositive WebkitFlexShrink WebkitLineClamp".split(" "));function Y0(e,t,a){var o=t.indexOf("--")===0;a==null||typeof a=="boolean"||a===""?o?e.setProperty(t,""):t==="float"?e.cssFloat="":e[t]="":o?e.setProperty(t,a):typeof a!="number"||a===0||by.has(t)?t==="float"?e.cssFloat=a:e[t]=(""+a).trim():e[t]=a+"px"}function Vh(e,t,a){if(t!=null&&typeof t!="object")throw Error(A(62));if(e=e.style,a!=null){for(var o in a)!a.hasOwnProperty(o)||t!=null&&t.hasOwnProperty(o)||(o.indexOf("--")===0?e.setProperty(o,""):o==="float"?e.cssFloat="":e[o]="",ee=!0);for(var l in t)o=t[l],t.hasOwnProperty(l)&&a[l]!==o&&(Y0(e,l,o),ee=!0)}else for(var i in t)t.hasOwnProperty(i)&&Y0(e,i,t[i])}function Tc(e){if(e.indexOf("-")===-1)return!1;switch(e){case"annotation-xml":case"color-profile":case"font-face":case"font-face-src":case"font-face-uri":case"font-face-format":case"font-face-name":case"missing-glyph":return!1;default:return!0}}var Ay=new Map([["acceptCharset","accept-charset"],["htmlFor","for"],["httpEquiv","http-equiv"],["crossOrigin","crossorigin"],["accentHeight","accent-height"],["alignmentBaseline","alignment-baseline"],["arabicForm","arabic-form"],["baselineShift","baseline-shift"],["capHeight","cap-height"],["clipPath","clip-path"],["clipRule","clip-rule"],["colorInterpolation","color-interpolation"],["colorInterpolationFilters","color-interpolation-filters"],["colorProfile","color-profile"],["colorRendering","color-rendering"],["dominantBaseline","dominant-baseline"],["enableBackground","enable-background"],["fillOpacity","fill-opacity"],["fillRule","fill-rule"],["floodColor","flood-color"],["floodOpacity","flood-opacity"],["fontFamily","font-family"],["fontSize","font-size"],["fontSizeAdjust","font-size-adjust"],["fontStretch","font-stretch"],["fontStyle","font-style"],["fontVariant","font-variant"],["fontWeight","font-weight"],["glyphName","glyph-name"],["glyphOrientationHorizontal","glyph-orientation-horizontal"],["glyphOrientationVertical","glyph-orientation-vertical"],["horizAdvX","horiz-adv-x"],["horizOriginX","horiz-origin-x"],["imageRendering","image-rendering"],["letterSpacing","letter-spacing"],["lightingColor","lighting-color"],["markerEnd","marker-end"],["markerMid","marker-mid"],["markerStart","marker-start"],["maskType","mask-type"],["overlinePosition","overline-position"],["overlineThickness","overline-thickness"],["paintOrder","paint-order"],["panose-1","panose-1"],["pointerEvents","pointer-events"],["renderingIntent","rendering-intent"],["shapeRendering","shape-rendering"],["stopColor","stop-color"],["stopOpacity","stop-opacity"],["strikethroughPosition","strikethrough-position"],["strikethroughThickness","strikethrough-thickness"],["strokeDasharray","stroke-dasharray"],["strokeDashoffset","stroke-dashoffset"],["strokeLinecap","stroke-linecap"],["strokeLinejoin","stroke-linejoin"],["strokeMiterlimit","stroke-miterlimit"],["strokeOpacity","stroke-opacity"],["strokeWidth","stroke-width"],["textAnchor","text-anchor"],["textDecoration","text-decoration"],["textRendering","text-rendering"],["transformOrigin","transform-origin"],["underlinePosition","underline-position"],["underlineThickness","underline-thickness"],["unicodeBidi","unicode-bidi"],["unicodeRange","unicode-range"],["unitsPerEm","units-per-em"],["vAlphabetic","v-alphabetic"],["vHanging","v-hanging"],["vIdeographic","v-ideographic"],["vMathematical","v-mathematical"],["vectorEffect","vector-effect"],["vertAdvY","vert-adv-y"],["vertOriginX","vert-origin-x"],["vertOriginY","vert-origin-y"],["wordSpacing","word-spacing"],["writingMode","writing-mode"],["xmlnsXlink","xmlns:xlink"],["xHeight","x-height"]]),Cy=/^[\u0000-\u001F ]*j[\r\n\t]*a[\r\n\t]*v[\r\n\t]*a[\r\n\t]*s[\r\n\t]*c[\r\n\t]*r[\r\n\t]*i[\r\n\t]*p[\r\n\t]*t[\r\n\t]*:/i;function mn(e){return Cy.test(""+e)?"javascript:throw new Error('React has blocked a javascript: URL as a security precaution.')":e}function wa(){}var Of=null;function Mc(e){return e=e.target||e.srcElement||window,e.correspondingUseElement&&(e=e.correspondingUseElement),e.nodeType===3?e.parentNode:e}var Ml=null,ql=null;function G0(e){var t=ci(e);if(t&&(e=t.stateNode)){var a=e[kt]||null;e:switch(e=t.stateNode,t.type){case"input":if(zf(e,a.value,a.defaultValue,a.defaultValue,a.checked,a.defaultChecked,a.type,a.name),t=a.name,a.type==="radio"&&t!=null){for(a=e;a.parentNode;)a=a.parentNode;for(a=a.querySelectorAll('input[name="'+ia(""+t)+'"][type="radio"]'),t=0;t<a.length;t++){var o=a[t];if(o!==e&&o.form===e.form){var l=o[kt]||null;if(!l)throw Error(A(90));zf(o,l.value,l.defaultValue,l.defaultValue,l.checked,l.defaultChecked,l.type,l.name)}}for(t=0;t<a.length;t++)o=a[t],o.form===e.form&&Th(o)}break e;case"textarea":Dh(e,a.value,a.defaultValue);break e;case"select":t=a.value,t!=null&&Ql(e,!!a.multiple,t,!1)}}}var qu=!1;function Nh(e,t,a){if(qu)return e(t,a);qu=!0;try{var o=e(t);return o}finally{if(qu=!1,(Ml!==null||ql!==null)&&(ys(),Ml&&(t=Ml,e=ql,ql=Ml=null,G0(t),e)))for(t=0;t<e.length;t++)G0(e[t])}}function lr(e,t){var a=e.stateNode;if(a===null)return null;var o=a[kt]||null;if(o===null)return null;a=o[t];e:switch(t){case"onClick":case"onClickCapture":case"onDoubleClick":case"onDoubleClickCapture":case"onMouseDown":case"onMouseDownCapture":case"onMouseMove":case"onMouseMoveCapture":case"onMouseUp":case"onMouseUpCapture":case"onMouseEnter":(o=!o.disabled)||(e=e.type,o=!(e==="button"||e==="input"||e==="select"||e==="textarea")),e=!o;break e;default:e=!1}if(e)return null;if(a&&typeof a!="function")throw Error(A(231,t,typeof a));return a}var Qa=!(typeof window>"u"||typeof window.document>"u"||typeof window.document.createElement>"u"),Ef=!1;if(Qa)try{Al={},Object.defineProperty(Al,"passive",{get:function(){Ef=!0}}),window.addEventListener("test",Al,Al),window.removeEventListener("test",Al,Al)}catch{Ef=!1}var Al,uo=null,Dc=null,dn=null;function Yh(){if(dn)return dn;var e,t=Dc,a=t.length,o,l="value"in uo?uo.value:uo.textContent,i=l.length;for(e=0;e<a&&t[e]===l[e];e++);var r=a-e;for(o=1;o<=r&&t[a-o]===l[i-o];o++);return dn=l.slice(e,1<o?1-o:void 0)}function pn(e){var t=e.keyCode;return"charCode"in e?(e=e.charCode,e===0&&t===13&&(e=13)):e=t,e===10&&(e=13),32<=e||e===13?e:0}function Kr(){return!0}function H0(){return!1}function Rt(e){function t(a,o,l,i,r){this._reactName=a,this._targetInst=l,this.type=o,this.nativeEvent=i,this.target=r,this.currentTarget=null;for(var n in e)e.hasOwnProperty(n)&&(a=e[n],this[n]=a?a(i):i[n]);return this.isDefaultPrevented=(i.defaultPrevented!=null?i.defaultPrevented:i.returnValue===!1)?Kr:H0,this.isPropagationStopped=H0,this}return ce(t.prototype,{preventDefault:function(){this.defaultPrevented=!0;var a=this.nativeEvent;a&&(a.preventDefault?a.preventDefault():typeof a.returnValue!="unknown"&&(a.returnValue=!1),this.isDefaultPrevented=Kr)},stopPropagation:function(){var a=this.nativeEvent;a&&(a.stopPropagation?a.stopPropagation():typeof a.cancelBubble!="unknown"&&(a.cancelBubble=!0),this.isPropagationStopped=Kr)},persist:function(){},isPersistent:Kr}),t}var Uo={eventPhase:0,bubbles:0,cancelable:0,timeStamp:function(e){return e.timeStamp||Date.now()},defaultPrevented:0,isTrusted:0},ns=Rt(Uo),Cr=ce({},Uo,{view:0,detail:0}),wy=Rt(Cr),Xu,Lu,Ri,ss=ce({},Cr,{screenX:0,screenY:0,clientX:0,clientY:0,pageX:0,pageY:0,ctrlKey:0,shiftKey:0,altKey:0,metaKey:0,getModifierState:Rc,button:0,buttons:0,relatedTarget:function(e){return e.relatedTarget===void 0?e.fromElement===e.srcElement?e.toElement:e.fromElement:e.relatedTarget},movementX:function(e){return"movementX"in e?e.movementX:(e!==Ri&&(Ri&&e.type==="mousemove"?(Xu=e.screenX-Ri.screenX,Lu=e.screenY-Ri.screenY):Lu=Xu=0,Ri=e),Xu)},movementY:function(e){return"movementY"in e?e.movementY:Lu}}),F0=Rt(ss),By=ce({},ss,{dataTransfer:0}),zy=Rt(By),Oy=ce({},Cr,{relatedTarget:0}),Iu=Rt(Oy),Ey=ce({},Uo,{animationName:0,elapsedTime:0,pseudoElement:0}),Uy=Rt(Ey),Ty=ce({},Uo,{clipboardData:function(e){return"clipboardData"in e?e.clipboardData:window.clipboardData}}),My=Rt(Ty),Dy=ce({},Uo,{data:0}),k0=Rt(Dy),Ry={Esc:"Escape",Spacebar:" ",Left:"ArrowLeft",Up:"ArrowUp",Right:"ArrowRight",Down:"ArrowDown",Del:"Delete",Win:"OS",Menu:"ContextMenu",Apps:"ContextMenu",Scroll:"ScrollLock",MozPrintableKey:"Unidentified"},Vy={8:"Backspace",9:"Tab",12:"Clear",13:"Enter",16:"Shift",17:"Control",18:"Alt",19:"Pause",20:"CapsLock",27:"Escape",32:" ",33:"PageUp",34:"PageDown",35:"End",36:"Home",37:"ArrowLeft",38:"ArrowUp",39:"ArrowRight",40:"ArrowDown",45:"Insert",46:"Delete",112:"F1",113:"F2",114:"F3",115:"F4",116:"F5",117:"F6",118:"F7",119:"F8",120:"F9",121:"F10",122:"F11",123:"F12",144:"NumLock",145:"ScrollLock",224:"Meta"},Ny={Alt:"altKey",Control:"ctrlKey",Meta:"metaKey",Shift:"shiftKey"};function Yy(e){var t=this.nativeEvent;return t.getModifierState?t.getModifierState(e):(e=Ny[e])?!!t[e]:!1}function Rc(){return Yy}var Gy=ce({},Cr,{key:function(e){if(e.key){var t=Ry[e.key]||e.key;if(t!=="Unidentified")return t}return e.type==="keypress"?(e=pn(e),e===13?"Enter":String.fromCharCode(e)):e.type==="keydown"||e.type==="keyup"?Vy[e.keyCode]||"Unidentified":""},code:0,location:0,ctrlKey:0,shiftKey:0,altKey:0,metaKey:0,repeat:0,locale:0,getModifierState:Rc,charCode:function(e){return e.type==="keypress"?pn(e):0},keyCode:function(e){return e.type==="keydown"||e.type==="keyup"?e.keyCode:0},which:function(e){return e.type==="keypress"?pn(e):e.type==="keydown"||e.type==="keyup"?e.keyCode:0}}),Hy=Rt(Gy),Fy=ce({},ss,{pointerId:0,width:0,height:0,pressure:0,tangentialPressure:0,tiltX:0,tiltY:0,twist:0,pointerType:0,isPrimary:0}),Q0=Rt(Fy),ky=ce({},Uo,{submitter:0}),Qy=Rt(ky),qy=ce({},Cr,{touches:0,targetTouches:0,changedTouches:0,altKey:0,metaKey:0,ctrlKey:0,shiftKey:0,getModifierState:Rc}),Xy=Rt(qy),Ly=ce({},Uo,{propertyName:0,elapsedTime:0,pseudoElement:0}),Iy=Rt(Ly),jy=ce({},ss,{deltaX:function(e){return"deltaX"in e?e.deltaX:"wheelDeltaX"in e?-e.wheelDeltaX:0},deltaY:function(e){return"deltaY"in e?e.deltaY:"wheelDeltaY"in e?-e.wheelDeltaY:"wheelDelta"in e?-e.wheelDelta:0},deltaZ:0,deltaMode:0}),Ky=Rt(jy),Zy=ce({},Uo,{newState:0,oldState:0,source:0}),Py=Rt(Zy),Wy=[9,13,27,32],Vc=Qa&&"CompositionEvent"in window,Xi=null;Qa&&"documentMode"in document&&(Xi=document.documentMode);var Jy=Qa&&"TextEvent"in window&&!Xi,Gh=Qa&&(!Vc||Xi&&8<Xi&&11>=Xi),q0=" ",X0=!1;function Hh(e,t){switch(e){case"keyup":return Wy.indexOf(t.keyCode)!==-1;case"keydown":return t.keyCode!==229;case"keypress":case"mousedown":case"focusout":return!0;default:return!1}}function Fh(e){return e=e.detail,typeof e=="object"&&"data"in e?e.data:null}var Dl=!1;function $y(e,t){switch(e){case"compositionend":return Fh(t);case"keypress":return t.which!==32?null:(X0=!0,q0);case"textInput":return e=t.data,e===q0&&X0?null:e;default:return null}}function eS(e,t){if(Dl)return e==="compositionend"||!Vc&&Hh(e,t)?(e=Yh(),dn=Dc=uo=null,Dl=!1,e):null;switch(e){case"paste":return null;case"keypress":if(!(t.ctrlKey||t.altKey||t.metaKey)||t.ctrlKey&&t.altKey){if(t.char&&1<t.char.length)return t.char;if(t.which)return String.fromCharCode(t.which)}return null;case"compositionend":return Gh&&t.locale!=="ko"?null:t.data;default:return null}}var tS={color:!0,date:!0,datetime:!0,"datetime-local":!0,email:!0,month:!0,number:!0,password:!0,range:!0,search:!0,tel:!0,text:!0,time:!0,url:!0,week:!0};function L0(e){var t=e&&e.nodeName&&e.nodeName.toLowerCase();return t==="input"?!!tS[e.type]:t==="textarea"}function kh(e,t,a,o){Ml?ql?ql.push(o):ql=[o]:Ml=o,t=as(t,"onChange"),0<t.length&&(a=new ns("onChange","change",null,a,o),e.push({event:a,listeners:t}))}var Li=null,ir=null;function aS(e){N1(e,0)}function us(e){var t=ki(e);if(Th(t))return e}function I0(e,t){if(e==="change")return t}var Qh=!1;Qa&&(Qa?(Pr="oninput"in document,Pr||(ju=document.createElement("div"),ju.setAttribute("oninput","return;"),Pr=typeof ju.oninput=="function"),Zr=Pr):Zr=!1,Qh=Zr&&(!document.documentMode||9<document.documentMode));var Zr,Pr,ju;function j0(){Li&&(Li.detachEvent("onpropertychange",qh),ir=Li=null)}function qh(e){if(e.propertyName==="value"&&us(ir)){var t=[];kh(t,ir,e,Mc(e)),Nh(aS,t)}}function oS(e,t,a){e==="focusin"?(j0(),Li=t,ir=a,Li.attachEvent("onpropertychange",qh)):e==="focusout"&&j0()}function lS(e){if(e==="selectionchange"||e==="keyup"||e==="keydown")return us(ir)}function iS(e,t){if(e==="click")return us(t)}function rS(e,t){if(e==="input"||e==="change")return us(t)}function nS(e,t){return e===t&&(e!==0||1/e===1/t)||e!==e&&t!==t}var Wt=typeof Object.is=="function"?Object.is:nS;function rr(e,t){if(Wt(e,t))return!0;if(typeof e!="object"||e===null||typeof t!="object"||t===null)return!1;var a=Object.keys(e),o=Object.keys(t);if(a.length!==o.length)return!1;for(o=0;o<a.length;o++){var l=a[o];if(!wf.call(t,l)||!Wt(e[l],t[l]))return!1}return!0}function Uf(e){if(e=e||(typeof document<"u"?document:void 0),typeof e>"u")return null;try{return e.activeElement||e.body}catch{return e.body}}function K0(e){for(;e&&e.firstChild;)e=e.firstChild;return e}function Z0(e,t){var a=K0(e);e=0;for(var o;a;){if(a.nodeType===3){if(o=e+a.textContent.length,e<=t&&o>=t)return{node:a,offset:t-e};e=o}e:{for(;a;){if(a.nextSibling){a=a.nextSibling;break e}a=a.parentNode}a=void 0}a=K0(a)}}function Xh(e,t){return e&&t?e===t?!0:e&&e.nodeType===3?!1:t&&t.nodeType===3?Xh(e,t.parentNode):"contains"in e?e.contains(t):e.compareDocumentPosition?!!(e.compareDocumentPosition(t)&16):!1:!1}function Lh(e){e=e!=null&&e.ownerDocument!=null&&e.ownerDocument.defaultView!=null?e.ownerDocument.defaultView:window;for(var t=Uf(e.document);t instanceof e.HTMLIFrameElement;){try{var a=typeof t.contentWindow.location.href=="string"}catch{a=!1}if(a)e=t.contentWindow;else break;t=Uf(e.document)}return t}function Nc(e){var t=e&&e.nodeName&&e.nodeName.toLowerCase();return t&&(t==="input"&&(e.type==="text"||e.type==="search"||e.type==="tel"||e.type==="url"||e.type==="password")||t==="textarea"||e.contentEditable==="true")}var sS=Qa&&"documentMode"in document&&11>=document.documentMode,Rl=null,Tf=null,Ii=null,Mf=!1;function P0(e,t,a){var o=a.window===a?a.document:a.nodeType===9?a:a.ownerDocument;Mf||Rl==null||Rl!==Uf(o)||(o=Rl,"selectionStart"in o&&Nc(o)?o={start:o.selectionStart,end:o.selectionEnd}:(o=(o.ownerDocument&&o.ownerDocument.defaultView||window).getSelection(),o={anchorNode:o.anchorNode,anchorOffset:o.anchorOffset,focusNode:o.focusNode,focusOffset:o.focusOffset}),Ii&&rr(Ii,o)||(Ii=o,o=as(Tf,"onSelect"),0<o.length&&(t=new ns("onSelect","select",null,t,a),e.push({event:t,listeners:o}),t.target=Rl)))}function Vo(e,t){var a={};return a[e.toLowerCase()]=t.toLowerCase(),a["Webkit"+e]="webkit"+t,a["Moz"+e]="moz"+t,a}var Vl={animationend:Vo("Animation","AnimationEnd"),animationiteration:Vo("Animation","AnimationIteration"),animationstart:Vo("Animation","AnimationStart"),transitionrun:Vo("Transition","TransitionRun"),transitionstart:Vo("Transition","TransitionStart"),transitioncancel:Vo("Transition","TransitionCancel"),transitionend:Vo("Transition","TransitionEnd")},Ku={},Ih={};Qa&&(Ih=document.createElement("div").style,"AnimationEvent"in window||(delete Vl.animationend.animation,delete Vl.animationiteration.animation,delete Vl.animationstart.animation),"TransitionEvent"in window||delete Vl.transitionend.transition);function ol(e){if(Ku[e])return Ku[e];if(!Vl[e])return e;var t=Vl[e],a;for(a in t)if(t.hasOwnProperty(a)&&a in Ih)return Ku[e]=t[a];return e}var jh=ol("animationend"),Kh=ol("animationiteration"),Zh=ol("animationstart"),uS=ol("transitionrun"),fS=ol("transitionstart"),cS=ol("transitioncancel"),Ph=ol("transitionend"),Wh=new Map,Df="abort auxClick beforeToggle cancel canPlay canPlayThrough click close contextMenu copy cut drag dragEnd dragEnter dragExit dragLeave dragOver dragStart drop durationChange emptied encrypted ended error fullscreenChange fullscreenError gotPointerCapture input invalid keyDown keyPress keyUp load loadedData loadedMetadata loadStart lostPointerCapture mouseDown mouseMove mouseOut mouseOver mouseUp paste pause play playing pointerCancel pointerDown pointerMove pointerOut pointerOver pointerUp progress rateChange reset resize seeked seeking stalled submit suspend timeUpdate touchCancel touchEnd touchStart volumeChange scroll toggle touchMove waiting wheel".split(" ");Df.push("scrollEnd");function ga(e,t){Wh.set(e,t),al(t,[e])}var mS=0;function qa(e,t){if(e.name!=null&&e.name!=="auto")return e.name;if(t.autoName!==null)return t.autoName;e=pa.identifierPrefix;var a=mS++;return e="_"+e+"t_"+a.toString(32)+"_",t.autoName=e}function W0(e){if(e==null||typeof e=="string")return e;var t=null,a=Pl;if(a!==null)for(var o=0;o<a.length;o++){var l=e[a[o]];if(l!=null){if(l==="none")return"none";t=t==null?l:t+(" "+l)}}return t??e.default}function Za(e,t){return e=W0(e),t=W0(t),t==null?e==="auto"?null:e:t==="auto"?null:t}var Vn=typeof reportError=="function"?reportError:function(e){if(typeof window=="object"&&typeof window.ErrorEvent=="function"){var t=new window.ErrorEvent("error",{bubbles:!0,cancelable:!0,message:typeof e=="object"&&e!==null&&typeof e.message=="string"?String(e.message):String(e),error:e});if(!window.dispatchEvent(t))return}else if(typeof process=="object"&&typeof process.emit=="function"){process.emit("uncaughtException",e);return}console.error(e)},aa=[],Nl=0,Yc=0;function fs(){for(var e=Nl,t=Yc=Nl=0;t<e;){var a=aa[t];aa[t++]=null;var o=aa[t];aa[t++]=null;var l=aa[t];aa[t++]=null;var i=aa[t];if(aa[t++]=null,o!==null&&l!==null){var r=o.pending;r===null?l.next=l:(l.next=r.next,r.next=l),o.pending=l}i!==0&&Jh(a,l,i)}}function cs(e,t,a,o){aa[Nl++]=e,aa[Nl++]=t,aa[Nl++]=a,aa[Nl++]=o,Yc|=o,e.lanes|=o,e=e.alternate,e!==null&&(e.lanes|=o)}function Gc(e,t,a,o){return cs(e,t,a,o),Nn(e)}function ll(e,t){return cs(e,null,null,t),Nn(e)}function Jh(e,t,a){e.lanes|=a;var o=e.alternate;o!==null&&(o.lanes|=a);for(var l=!1,i=e.return;i!==null;)i.childLanes|=a,o=i.alternate,o!==null&&(o.childLanes|=a),i.tag===22&&(e=i.stateNode,e===null||e._visibility&1||(l=!0)),e=i,i=i.return;return e.tag===3?(i=e.stateNode,l&&t!==null&&(l=31-Zt(a),e=i.hiddenUpdates,o=e[l],o===null?e[l]=[t]:o.push(t),t.lane=a|536870912),i):null}function Nn(e){if(50<ar)throw ar=0,Cn=null,Error(A(185));for(var t=e.return;t!==null;)e=t,t=e.return;return e.tag===3?e.stateNode:null}var Yl={};function dS(e,t,a,o){this.tag=e,this.key=a,this.sibling=this.child=this.return=this.stateNode=this.type=this.elementType=null,this.index=0,this.refCleanup=this.ref=null,this.pendingProps=t,this.dependencies=this.memoizedState=this.updateQueue=this.memoizedProps=null,this.mode=o,this.subtreeFlags=this.flags=0,this.deletions=null,this.childLanes=this.lanes=0,this.alternate=null}function Gt(e,t,a,o){return new dS(e,t,a,o)}function Hc(e){return e=e.prototype,!(!e||!e.isReactComponent)}function Fa(e,t){var a=e.alternate;return a===null?(a=Gt(e.tag,t,e.key,e.mode),a.elementType=e.elementType,a.type=e.type,a.stateNode=e.stateNode,a.alternate=e,e.alternate=a):(a.pendingProps=t,a.type=e.type,a.flags=0,a.subtreeFlags=0,a.deletions=null),a.flags=e.flags&1206910976,a.childLanes=e.childLanes,a.lanes=e.lanes,a.child=e.child,a.memoizedProps=e.memoizedProps,a.memoizedState=e.memoizedState,a.updateQueue=e.updateQueue,t=e.dependencies,a.dependencies=t===null?null:{lanes:t.lanes,firstContext:t.firstContext},a.sibling=e.sibling,a.index=e.index,a.ref=e.ref,a.refCleanup=e.refCleanup,a}function $h(e,t){e.flags&=1206910978;var a=e.alternate;return a===null?(e.childLanes=0,e.lanes=t,e.child=null,e.subtreeFlags=0,e.memoizedProps=null,e.memoizedState=null,e.updateQueue=null,e.dependencies=null,e.stateNode=null):(e.childLanes=a.childLanes,e.lanes=a.lanes,e.child=a.child,e.subtreeFlags=0,e.deletions=null,e.memoizedProps=a.memoizedProps,e.memoizedState=a.memoizedState,e.updateQueue=a.updateQueue,e.type=a.type,t=a.dependencies,e.dependencies=t===null?null:{lanes:t.lanes,firstContext:t.firstContext}),e}function gn(e,t,a,o,l,i){var r=0;if(o=e,typeof o=="function")Hc(o)&&(r=1);else if(typeof o=="string")r=Hb(e,a,Oa.current)?26:e==="html"||e==="head"||e==="body"?27:5;else e:switch(o){case yf:return e=Gt(31,a,t,l),e.elementType=yf,e.lanes=i,e;case Ul:return qo(a.children,l,i,t);case hh:r=8,l|=24;break;case vf:return e=Gt(12,a,t,l|2),e.elementType=vf,e.lanes=i,e;case _f:return e=Gt(13,a,t,l),e.elementType=_f,e.lanes=i,e;case xf:return e=Gt(19,a,t,l),e.elementType=xf,e.lanes=i,e;case ey:case Sf:return e=l|32,e=Gt(30,a,t,e),e.elementType=Sf,e.lanes=i,e.stateNode={autoName:null,paired:null,clones:null,ref:null},e;default:if(typeof o=="object"&&o!==null)switch(o.$$typeof){case Ca:r=10;break e;case vh:r=9;break e;case Bc:r=11;break e;case zc:r=14;break e;case io:r=16,o=null;break e}r=29,a=Error(A(130,e===null?"null":typeof e,"")),o=null}return t=Gt(r,a,t,l),t.elementType=e,t.type=o,t.lanes=i,t}function qo(e,t,a,o){return e=Gt(7,e,o,t),e.lanes=a,e}function Zu(e,t,a){return e=Gt(6,e,null,t),e.lanes=a,e}function ev(e){var t=Gt(18,null,null,0);return t.stateNode=e,t}function Pu(e,t,a){return t=Gt(4,e.children!==null?e.children:[],e.key,t),t.lanes=a,t.stateNode={containerInfo:e.containerInfo,pendingChildren:null,implementation:e.implementation},t}var J0=new WeakMap;function ra(e,t){if(typeof e=="object"&&e!==null){var a=J0.get(e);return a!==void 0?a:(t={value:e,source:t,stack:U0(t)},J0.set(e,t),t)}return{value:e,source:t,stack:U0(t)}}var Gl=[],Hl=0,Yn=null,nr=0,oa=[],la=0,wo=null,Ba=1,za="";function Ga(e,t){Gl[Hl++]=nr,Gl[Hl++]=Yn,Yn=e,nr=t}function tv(e,t,a){oa[la++]=Ba,oa[la++]=za,oa[la++]=wo,wo=e;var o=Ba;e=za;var l=32-Zt(o)-1;o&=~(1<<l),a+=1;var i=32-Zt(t)+l;if(30<i){var r=l-l%5;i=(o&(1<<r)-1).toString(32),o>>=r,l-=r,Ba=1<<32-Zt(t)+l|a<<l|o,za=i+e}else Ba=1<<i|a<<l|o,za=e}function ms(e){e.return!==null&&(Ga(e,1),tv(e,1,0))}function Fc(e){for(;e===Yn;)Yn=Gl[--Hl],Gl[Hl]=null,nr=Gl[--Hl],Gl[Hl]=null;for(;e===wo;)wo=oa[--la],oa[la]=null,za=oa[--la],oa[la]=null,Ba=oa[--la],oa[la]=null}function av(e,t){oa[la++]=Ba,oa[la++]=za,oa[la++]=wo,Ba=t.id,za=t.overflow,wo=e}var ft=null,ve=null,Q=!1,ho=null,na=!1,Rf=Error(A(519));function Bo(e){var t=Error(A(418,1<arguments.length&&arguments[1]!==void 0&&arguments[1]?"text":"HTML",""));throw sr(ra(t,e)),Rf}function $0(e){var t=e.stateNode,a=e.type,o=e.memoizedProps;switch(t[gt]=e,t[kt]=o,a){case"dialog":X("cancel",t),X("close",t);break;case"iframe":case"object":case"embed":X("load",t);break;case"video":case"audio":for(a=0;a<mr.length;a++)X(mr[a],t);break;case"source":X("error",t);break;case"img":case"image":case"link":X("error",t),X("load",t);break;case"details":X("toggle",t);break;case"input":X("invalid",t),Mh(t,o.value,o.defaultValue,o.checked,o.defaultChecked,o.type,o.name,!0);break;case"select":X("invalid",t);break;case"textarea":X("invalid",t),Rh(t,o.value,o.defaultValue,o.children)}a=o.children,typeof a!="string"&&typeof a!="number"&&typeof a!="bigint"||t.textContent===""+a||o.suppressHydrationWarning===!0||G1(t.textContent,a)?(o.popover!=null&&(X("beforetoggle",t),X("toggle",t)),o.onScroll!=null&&X("scroll",t),o.onScrollEnd!=null&&X("scrollend",t),o.onClick!=null&&(t.onclick=wa),t=!0):t=!1,t||Bo(e,!0)}function Gn(e){for(ft=e.return;ft;)switch(ft.tag){case 5:case 31:case 13:na=!1;return;case 27:case 3:na=!0;return;default:ft=ft.return}}function Cl(e){if(e!==ft)return!1;if(!Q)return Gn(e),Q=!0,!1;var t=e.tag,a;if((a=t!==3&&t!==27)&&((a=t===5)&&(a=e.type,a=!(a!=="form"&&a!=="button")||_c(e.type,e.memoizedProps)),a=!a),a&&ve&&Bo(e),Gn(e),t===13){if(e=e.memoizedState,e=e!==null?e.dehydrated:null,!e)throw Error(A(317));ve=Zg(e)}else if(t===31){if(e=e.memoizedState,e=e!==null?e.dehydrated:null,!e)throw Error(A(317));ve=Zg(e)}else t===27?(t=ve,To(e.type)?(e=bc,bc=null,ve=e):ve=t):ve=ft?sa(e.stateNode.nextSibling):null;return!0}function jo(){ve=ft=null,Q=!1}function Wu(){var e=ho;return e!==null&&(Nt===null?Nt=e:Nt.push.apply(Nt,e),ho=null),e}function sr(e){ho===null?ho=[e]:ho.push(e)}var Vf=Ta(null),il=null,Ha=null;function fo(e,t,a){_e(Vf,t._currentValue),t._currentValue=a}function ka(e){e._currentValue=Vf.current,vt(Vf)}function hn(e,t,a){for(;e!==null;){var o=e.alternate;if((e.childLanes&t)!==t?(e.childLanes|=t,o!==null&&(o.childLanes|=t)):o!==null&&(o.childLanes&t)!==t&&(o.childLanes|=t),e===a)break;e=e.return}}function Nf(e,t,a,o){var l=e.child;for(l!==null&&(l.return=e);l!==null;){var i=l.dependencies;if(i!==null){var r=l.child;i=i.firstContext;e:for(;i!==null;){var n=i;i=l;for(var s=0;s<t.length;s++)if(n.context===t[s]){i.lanes|=a,n=i.alternate,n!==null&&(n.lanes|=a),hn(i.return,a,e),o||(r=null);break e}i=n.next}}else if(l.tag===18){if(r=l.return,r===null)throw Error(A(341));r.lanes|=a,i=r.alternate,i!==null&&(i.lanes|=a),hn(r,a,e),r=null}else l.tag===13&&l.memoizedState!==null&&l.memoizedState.dehydrated===null?(l.lanes|=a,r=l.alternate,r!==null&&(r.lanes|=a),hn(l.return,a,e),r=l.child,r=r!==null?r.sibling:null):r=l.child;if(r!==null)r.return=l;else for(r=l;r!==null;){if(r===e){r=null;break}if(l=r.sibling,l!==null){l.return=r.return,r=l;break}r=r.return}l=r}}function Ko(e,t,a,o){e=null;for(var l=t,i=!1;l!==null;){if(!i){if((l.flags&524288)!==0)i=!0;else if((l.flags&262144)!==0)break}if(l.tag===10){var r=l.alternate;if(r===null)throw Error(A(387));if(r=r.memoizedProps,r!==null){var n=l.type;Wt(l.pendingProps.value,r.value)||(e!==null?e.push(n):e=[n])}}else if(l===Un.current){if(r=l.alternate,r===null)throw Error(A(387));r.memoizedState.memoizedState!==l.memoizedState.memoizedState&&(e!==null?e.push(ni):e=[ni])}l=l.return}return e!==null&&Nf(t,e,a,o),t.flags|=262144,e!==null}function Hn(e){for(e=e.firstContext;e!==null;){if(!Wt(e.context._currentValue,e.memoizedValue))return!0;e=e.next}return!1}function Zo(e){il=e,Ha=null,e=e.dependencies,e!==null&&(e.firstContext=null)}function ht(e){return ov(il,e)}function Wr(e,t){return il===null&&Zo(e),ov(e,t)}function ov(e,t){var a=t._currentValue;if(t={context:t,memoizedValue:a,next:null},Ha===null){if(e===null)throw Error(A(308));Ha=t,e.dependencies={lanes:0,firstContext:t},e.flags|=524288}else Ha=Ha.next=t;return a}var pS=typeof AbortController<"u"?AbortController:function(){var e=[],t=this.signal={aborted:!1,addEventListener:function(a,o){e.push(o)}};this.abort=function(){t.aborted=!0,e.forEach(function(a){return a()})}},gS=at.unstable_scheduleCallback,hS=at.unstable_NormalPriority,je={$$typeof:Ca,Consumer:null,Provider:null,_currentValue:null,_currentValue2:null,_threadCount:0};function kc(){return{controller:new pS,data:new Map,refCount:0}}function wr(e){e.refCount--,e.refCount===0&&gS(hS,function(){e.controller.abort()})}function eg(e,t){if((e.pendingLanes&4194048)!==0){var a=e.transitionTypes;for(a===null&&(a=e.transitionTypes=[]),e=0;e<t.length;e++){var o=t[e];a.indexOf(o)===-1&&a.push(o)}}}var Qi=null;function vS(e){var t=e.transitionTypes;return e.transitionTypes=null,t}var ji=null,Yf=0,Po=0,Xl=null;function _S(e,t){if(ji===null){var a=ji=[];Yf=0,Po=gm(),Xl={status:"pending",value:void 0,then:function(o){a.push(o)}}}return Yf++,t.then(tg,tg),t}function tg(){if(--Yf===0&&(Qi=null,ji!==null)){Xl!==null&&(Xl.status="fulfilled");var e=ji;ji=null,Po=0,Xl=null;for(var t=0;t<e.length;t++)(0,e[t])()}}function xS(e,t){var a=[],o={status:"pending",value:null,reason:null,then:function(l){a.push(l)}};return e.then(function(){o.status="fulfilled",o.value=t;for(var l=0;l<a.length;l++)(0,a[l])(t)},function(l){for(o.status="rejected",o.reason=l,l=0;l<a.length;l++)(0,a[l])(void 0)}),o}var ag=N.S;N.S=function(e,t){if(S1=jt(),typeof t=="object"&&t!==null&&typeof t.then=="function"&&_S(e,t),Qi!==null)for(var a=li;a!==null;)eg(a,Qi),a=a.next;if(a=e.types,a!==null){for(var o=li;o!==null;)eg(o,a),o=o.next;if(Po!==0){o=Qi,o===null&&(o=Qi=[]);for(var l=0;l<a.length;l++){var i=a[l];o.indexOf(i)===-1&&o.push(i)}}}ag!==null&&ag(e,t)};var Xo=Ta(null);function Qc(){var e=Xo.current;return e!==null?e:fe.pooledCache}function vn(e,t){t===null?_e(Xo,Xo.current):_e(Xo,t.pool)}function lv(){var e=Qc();return e===null?null:{parent:je._currentValue,pool:e}}var mi=Error(A(460)),qc=Error(A(474)),ds=Error(A(542)),Fn={then:function(){}};function og(e){return e=e.status,e==="fulfilled"||e==="rejected"}function iv(e,t,a){switch(a=e[a],a===void 0?e.push(t):a!==t&&(t.then(wa,wa),t=a),t.status){case"fulfilled":return t.value;case"rejected":throw e=t.reason,ig(e),e===void 0&&!("reason"in t)?Error(A(600)):e;default:if(typeof t.status=="string")t.then(wa,wa);else{if(e=fe,e!==null&&100<e.shellSuspendCounter)throw Error(A(482));e=t,e.status="pending",e.then(function(o){if(t.status==="pending"){var l=t;l.status="fulfilled",l.value=o}},function(o){if(t.status==="pending"){var l=t;l.status="rejected",l.reason=o}})}switch(t.status){case"fulfilled":return t.value;case"rejected":throw e=t.reason,ig(e),e}throw Lo=t,mi}}function Go(e){try{var t=e._init;return t(e._payload)}catch(a){throw a!==null&&typeof a=="object"&&typeof a.then=="function"?(Lo=a,mi):a}}var Lo=null;function lg(){if(Lo===null)throw Error(A(459));var e=Lo;return Lo=null,e}function ig(e){if(e===mi||e===ds)throw Error(A(483))}var Ll=null,ur=0;function Jr(e){var t=ur;return ur+=1,Ll===null&&(Ll=[]),iv(Ll,e,t)}function ao(e,t){t=t.props.ref,e.ref=t!==void 0?t:null}function $r(e,t){throw t.$$typeof===$x?Error(A(525)):(e=Object.prototype.toString.call(t),Error(A(31,e==="[object Object]"?"object with keys {"+Object.keys(t).join(", ")+"}":e)))}function rv(e){function t(f,m){if(e){var g=f.deletions;g===null?(f.deletions=[m],f.flags|=16):g.push(m)}}function a(f,m){if(!e)return null;for(;m!==null;)t(f,m),m=m.sibling;return null}function o(f){for(var m=new Map;f!==null;)f.key===null?m.set(f.index,f):m.set(f.key,f),f=f.sibling;return m}function l(f,m){return f=Fa(f,m),f.index=0,f.sibling=null,f}function i(f,m,g){return f.index=g,e?(g=f.alternate,g!==null?(g=g.index,g<m?(f.flags|=2,m):g):(f.flags|=134217730,m)):(f.flags|=1048576,m)}function r(f){return e&&f.alternate===null&&(f.flags|=134217730),f}function n(f,m,g,_){return m===null||m.tag!==6?(m=Zu(g,f.mode,_),m.return=f,m):(m=l(m,g),m.return=f,m)}function s(f,m,g,_){var S=g.type;return S===Ul?(f=d(f,m,g.props.children,_,g.key),ao(f,g),f):m!==null&&(m.elementType===S||typeof S=="object"&&S!==null&&S.$$typeof===io&&Go(S)===m.type)?(m=l(m,g.props),ao(m,g),m.return=f,m):(m=gn(g.type,g.key,g.props,null,f.mode,_),ao(m,g),m.return=f,m)}function u(f,m,g,_){return m===null||m.tag!==4||m.stateNode.containerInfo!==g.containerInfo||m.stateNode.implementation!==g.implementation?(m=Pu(g,f.mode,_),m.return=f,m):(m=l(m,g.children||[]),m.return=f,m)}function d(f,m,g,_,S){return m===null||m.tag!==7?(m=qo(g,f.mode,_,S),m.return=f,m):(m=l(m,g),m.return=f,m)}function p(f,m,g){if(typeof m=="string"&&m!==""||typeof m=="number"||typeof m=="bigint")return m=Zu(""+m,f.mode,g),m.return=f,m;if(typeof m=="object"&&m!==null){switch(m.$$typeof){case qr:return g=gn(m.type,m.key,m.props,null,f.mode,g),ao(g,m),g.return=f,g;case Hi:return m=Pu(m,f.mode,g),m.return=f,m;case io:return m=Go(m),p(f,m,g)}if(Fi(m)||Di(m))return m=qo(m,f.mode,g,null),m.return=f,m;if(typeof m.then=="function")return p(f,Jr(m),g);if(m.$$typeof===Ca)return p(f,Wr(f,m),g);$r(f,m)}return null}function c(f,m,g,_){var S=m!==null?m.key:null;if(typeof g=="string"&&g!==""||typeof g=="number"||typeof g=="bigint")return S!==null?null:n(f,m,""+g,_);if(typeof g=="object"&&g!==null){switch(g.$$typeof){case qr:return g.key===S?s(f,m,g,_):null;case Hi:return g.key===S?u(f,m,g,_):null;case io:return g=Go(g),c(f,m,g,_)}if(Fi(g)||Di(g))return S!==null?null:d(f,m,g,_,null);if(typeof g.then=="function")return c(f,m,Jr(g),_);if(g.$$typeof===Ca)return c(f,m,Wr(f,g),_);$r(f,g)}return null}function h(f,m,g,_,S){if(typeof _=="string"&&_!==""||typeof _=="number"||typeof _=="bigint")return f=f.get(g)||null,n(m,f,""+_,S);if(typeof _=="object"&&_!==null){switch(_.$$typeof){case qr:return f=f.get(_.key===null?g:_.key)||null,s(m,f,_,S);case Hi:return f=f.get(_.key===null?g:_.key)||null,u(m,f,_,S);case io:return _=Go(_),h(f,m,g,_,S)}if(Fi(_)||Di(_))return f=f.get(g)||null,d(m,f,_,S,null);if(typeof _.then=="function")return h(f,m,g,Jr(_),S);if(_.$$typeof===Ca)return h(f,m,g,Wr(m,_),S);$r(m,_)}return null}function y(f,m,g,_){for(var S=null,C=null,b=m,z=m=0,M=null;b!==null&&z<g.length;z++){b.index>z?(M=b,b=null):M=b.sibling;var O=c(f,b,g[z],_);if(O===null){b===null&&(b=M);break}e&&b&&O.alternate===null&&t(f,b),m=i(O,m,z),C===null?S=O:C.sibling=O,C=O,b=M}if(z===g.length)return a(f,b),Q&&Ga(f,z),S;if(b===null){for(;z<g.length;z++)b=p(f,g[z],_),b!==null&&(m=i(b,m,z),C===null?S=b:C.sibling=b,C=b);return Q&&Ga(f,z),S}for(b=o(b);z<g.length;z++)M=h(b,f,z,g[z],_),M!==null&&(e&&(O=M.alternate,O!==null&&b.delete(O.key===null?z:O.key)),m=i(M,m,z),C===null?S=M:C.sibling=M,C=M);return e&&b.forEach(function(Y){return t(f,Y)}),Q&&Ga(f,z),S}function x(f,m,g,_){if(g==null)throw Error(A(151));for(var S=null,C=null,b=m,z=m=0,M=null,O=g.next();b!==null&&!O.done;z++,O=g.next()){b.index>z?(M=b,b=null):M=b.sibling;var Y=c(f,b,O.value,_);if(Y===null){b===null&&(b=M);break}e&&b&&Y.alternate===null&&t(f,b),m=i(Y,m,z),C===null?S=Y:C.sibling=Y,C=Y,b=M}if(O.done)return a(f,b),Q&&Ga(f,z),S;if(b===null){for(;!O.done;z++,O=g.next())O=p(f,O.value,_),O!==null&&(m=i(O,m,z),C===null?S=O:C.sibling=O,C=O);return Q&&Ga(f,z),S}for(b=o(b);!O.done;z++,O=g.next())O=h(b,f,z,O.value,_),O!==null&&(e&&(M=O.alternate,M!==null&&b.delete(M.key===null?z:M.key)),m=i(O,m,z),C===null?S=O:C.sibling=O,C=O);return e&&b.forEach(function(k){return t(f,k)}),Q&&Ga(f,z),S}function v(f,m,g,_){if(typeof g=="object"&&g!==null&&g.type===Ul&&g.key===null&&g.props.ref===void 0&&(g=g.props.children),typeof g=="object"&&g!==null){switch(g.$$typeof){case qr:e:{for(var S=g.key;m!==null;){if(m.key===S){if(S=g.type,S===Ul){if(m.tag===7){a(f,m.sibling),_=l(m,g.props.children),ao(_,g),_.return=f,f=_;break e}}else if(m.elementType===S||typeof S=="object"&&S!==null&&S.$$typeof===io&&Go(S)===m.type){a(f,m.sibling),_=l(m,g.props),ao(_,g),_.return=f,f=_;break e}a(f,m);break}else t(f,m);m=m.sibling}g.type===Ul?(_=qo(g.props.children,f.mode,_,g.key),ao(_,g),_.return=f,f=_):(_=gn(g.type,g.key,g.props,null,f.mode,_),ao(_,g),_.return=f,f=_)}return r(f);case Hi:e:{for(S=g.key;m!==null;){if(m.key===S)if(m.tag===4&&m.stateNode.containerInfo===g.containerInfo&&m.stateNode.implementation===g.implementation){a(f,m.sibling),_=l(m,g.children||[]),_.return=f,f=_;break e}else{a(f,m);break}else t(f,m);m=m.sibling}_=Pu(g,f.mode,_),_.return=f,f=_}return r(f);case io:return g=Go(g),v(f,m,g,_)}if(Fi(g))return y(f,m,g,_);if(Di(g)){if(S=Di(g),typeof S!="function")throw Error(A(150));return g=S.call(g),x(f,m,g,_)}if(typeof g.then=="function")return v(f,m,Jr(g),_);if(g.$$typeof===Ca)return v(f,m,Wr(f,g),_);$r(f,g)}return typeof g=="string"&&g!==""||typeof g=="number"||typeof g=="bigint"?(g=""+g,m!==null&&m.tag===6?(a(f,m.sibling),_=l(m,g),_.return=f,f=_):(a(f,m),_=Zu(g,f.mode,_),_.return=f,f=_),r(f)):a(f,m)}return function(f,m,g,_){try{ur=0;var S=v(f,m,g,_);return Ll=null,S}catch(b){if(b===mi||b===ds)throw b;var C=Gt(29,b,null,f.mode);return C.lanes=_,C.return=f,C}}}var Wo=rv(!0),nv=rv(!1),ro=!1;function Xc(e){e.updateQueue={baseState:e.memoizedState,firstBaseUpdate:null,lastBaseUpdate:null,shared:{pending:null,lanes:0,hiddenCallbacks:null},callbacks:null}}function Gf(e,t){e=e.updateQueue,t.updateQueue===e&&(t.updateQueue={baseState:e.baseState,firstBaseUpdate:e.firstBaseUpdate,lastBaseUpdate:e.lastBaseUpdate,shared:e.shared,callbacks:null})}function vo(e){return{lane:e,tag:0,payload:null,callback:null,next:null}}function _o(e,t,a){var o=e.updateQueue;if(o===null)return null;if(o=o.shared,(te&2)!==0){var l=o.pending;return l===null?t.next=t:(t.next=l.next,l.next=t),o.pending=t,t=Nn(e),Jh(e,null,a),t}return cs(e,o,t,a),Nn(e)}function Ki(e,t,a){if(t=t.updateQueue,t!==null&&(t=t.shared,(a&4194048)!==0)){var o=t.lanes;o&=e.pendingLanes,a|=o,t.lanes=a,Ch(e,a)}}function Ju(e,t){var a=e.updateQueue,o=e.alternate;if(o!==null&&(o=o.updateQueue,a===o)){var l=null,i=null;if(a=a.firstBaseUpdate,a!==null){do{var r={lane:a.lane,tag:a.tag,payload:a.payload,callback:null,next:null};i===null?l=i=r:i=i.next=r,a=a.next}while(a!==null);i===null?l=i=t:i=i.next=t}else l=i=t;a={baseState:o.baseState,firstBaseUpdate:l,lastBaseUpdate:i,shared:o.shared,callbacks:o.callbacks},e.updateQueue=a;return}e=a.lastBaseUpdate,e===null?a.firstBaseUpdate=t:e.next=t,a.lastBaseUpdate=t}var Hf=!1;function Zi(){if(Hf){var e=Xl;if(e!==null)throw e}}function Pi(e,t,a,o){Hf=!1;var l=e.updateQueue;ro=!1;var i=l.firstBaseUpdate,r=l.lastBaseUpdate,n=l.shared.pending;if(n!==null){l.shared.pending=null;var s=n,u=s.next;s.next=null,r===null?i=u:r.next=u,r=s;var d=e.alternate;d!==null&&(d=d.updateQueue,n=d.lastBaseUpdate,n!==r&&(n===null?d.firstBaseUpdate=u:n.next=u,d.lastBaseUpdate=s))}if(i!==null){var p=l.baseState;r=0,d=u=s=null,n=i;do{var c=n.lane&-536870913,h=c!==n.lane;if(h?(j&c)===c:(o&c)===c){c!==0&&c===Po&&(Hf=!0),d!==null&&(d=d.next={lane:0,tag:n.tag,payload:n.payload,callback:null,next:null});e:{var y=e,x=n;c=t;var v=a;switch(x.tag){case 1:if(y=x.payload,typeof y=="function"){p=y.call(v,p,c);break e}p=y;break e;case 3:y.flags=y.flags&-65537|128;case 0:if(y=x.payload,c=typeof y=="function"?y.call(v,p,c):y,c==null)break e;p=ce({},p,c);break e;case 2:ro=!0}}c=n.callback,c!==null&&(e.flags|=64,h&&(e.flags|=8192),h=l.callbacks,h===null?l.callbacks=[c]:h.push(c))}else h={lane:c,tag:n.tag,payload:n.payload,callback:n.callback,next:null},d===null?(u=d=h,s=p):d=d.next=h,r|=c;if(n=n.next,n===null){if(n=l.shared.pending,n===null)break;h=n,n=h.next,h.next=null,l.lastBaseUpdate=h,l.shared.pending=null}}while(!0);d===null&&(s=p),l.baseState=s,l.firstBaseUpdate=u,l.lastBaseUpdate=d,i===null&&(l.shared.lanes=0),Eo|=r,e.lanes=r,e.memoizedState=p}}function sv(e,t){if(typeof e!="function")throw Error(A(191,e));e.call(t)}function uv(e,t){var a=e.callbacks;if(a!==null)for(e.callbacks=null,e=0;e<a.length;e++)sv(a[e],t)}var zo=Ta(null),kn=Ta(0);function rg(e,t){e=ja,_e(kn,e),_e(zo,t),ja=e|t.baseLanes}function Ff(){_e(kn,ja),_e(zo,zo.current)}function Lc(){ja=kn.current,vt(zo),vt(kn)}var yt=Ta(null),Bt=null;function xo(e){var t=e.alternate;_e(_t,_t.current&1),_e(yt,e),Bt===null&&(t===null||zo.current!==null||t.memoizedState!==null)&&(Bt=e)}function kf(e){_e(_t,_t.current),_e(yt,e),Bt===null&&(Bt=e)}function fv(e){e.tag===22?(_e(_t,_t.current),_e(yt,e),Bt===null&&(Bt=e)):yo()}function yo(){_e(_t,_t.current),_e(yt,yt.current)}function Xt(e){vt(yt),Bt===e&&(Bt=null),vt(_t)}var _t=Ta(0);function fr(e,t){_e(yt,yt.current),_e(_t,t)}function Ic(e){vt(_t),vt(yt),Bt===e&&(Bt=null)}function Qn(e){for(var t=e;t!==null;){if(t.tag===13){var a=t.memoizedState;if(a!==null&&(a=a.dehydrated,a===null||Sc(a)||xm(a)))return t}else if(t.tag===19&&t.memoizedProps.revealOrder!=="independent"){if((t.flags&128)!==0)return t}else if(t.child!==null){t.child.return=t,t=t.child;continue}if(t===e)break;for(;t.sibling===null;){if(t.return===null||t.return===e)return null;t=t.return}t.sibling.return=t.return,t=t.sibling}return null}var Xa=0,F=null,ue=null,Ie=null,qn=!1,Il=!1,Jo=!1,Xn=0,cr=0,jl=null,yS=0;function De(){throw Error(A(321))}function jc(e,t){if(t===null)return!1;for(var a=0;a<t.length&&a<e.length;a++)if(!Wt(e[a],t[a]))return!1;return!0}function Kc(e,t,a,o,l,i){return Xa=i,F=t,t.memoizedState=null,t.updateQueue=null,t.lanes=0,N.H=e===null||e.memoizedState===null?kv:Qv,Jo=!1,i=a(o,l),Jo=!1,Il&&(i=mv(t,a,o,l)),cv(e),i}function cv(e){N.H=Ln;var t=ue!==null&&ue.next!==null;if(Xa=0,Ie=ue=F=null,qn=!1,cr=0,jl=null,t)throw Error(A(300));e===null||Ke||(e=e.dependencies,e!==null&&Hn(e)&&(Ke=!0))}function mv(e,t,a,o){F=e;var l=0;do{if(Il&&(jl=null),cr=0,Il=!1,25<=l)throw Error(A(301));if(l+=1,Ie=ue=null,e.updateQueue!=null){var i=e.updateQueue;i.lastEffect=null,i.events=null,i.stores=null,i.memoCache!=null&&(i.memoCache.index=0)}N.H=OS,i=t(a,o)}while(Il);return i}function SS(){var e=N.H,t=e.useState()[0];return t=typeof t.then=="function"?Br(t):t,e=e.useState()[0],(ue!==null?ue.memoizedState:null)!==e&&(F.flags|=1024),t}function Zc(){var e=Xn!==0;return Xn=0,e}function Pc(e,t,a){t.updateQueue=e.updateQueue,t.flags&=-2053,e.lanes&=~a}function Wc(e){if(qn){for(e=e.memoizedState;e!==null;){var t=e.queue;t!==null&&(t.pending=null),e=e.next}qn=!1}Xa=0,Ie=ue=F=null,Il=!1,cr=Xn=0,jl=null}function Dt(){var e={memoizedState:null,baseState:null,baseQueue:null,queue:null,next:null};return Ie===null?F.memoizedState=Ie=e:Ie=Ie.next=e,Ie}function Fe(){if(ue===null){var e=F.alternate;e=e!==null?e.memoizedState:null}else e=ue.next;var t=Ie===null?F.memoizedState:Ie.next;if(t!==null)Ie=t,ue=e;else{if(e===null)throw F.alternate===null?Error(A(467)):Error(A(310));ue=e,e={memoizedState:ue.memoizedState,baseState:ue.baseState,baseQueue:ue.baseQueue,queue:ue.queue,next:null},Ie===null?F.memoizedState=Ie=e:Ie=Ie.next=e}return Ie}function ps(){return{lastEffect:null,events:null,stores:null,memoCache:null}}function Br(e){var t=cr;return cr+=1,jl===null&&(jl=[]),e=iv(jl,e,t),t=F,(Ie===null?t.memoizedState:Ie.next)===null&&(t=t.alternate,N.H=t===null||t.memoizedState===null?kv:Qv),e}function gs(e){if(e!==null&&typeof e=="object"){if(typeof e.then=="function")return Br(e);if(e.$$typeof===ay)return;if(e.$$typeof===Ca)return ht(e)}throw Error(A(438,String(e)))}function Jc(e){var t=null,a=F.updateQueue;if(a!==null&&(t=a.memoCache),t==null){var o=F.alternate;o!==null&&(o=o.updateQueue,o!==null&&(o=o.memoCache,o!=null&&(t={data:o.data.map(function(l){return l.slice()}),index:0})))}if(t==null&&(t={data:[],index:0}),a===null&&(a=ps(),F.updateQueue=a),a.memoCache=t,a=t.data[t.index],a===void 0)for(a=t.data[t.index]=Array(e),o=0;o<e;o++)a[o]=ty;return t.index++,a}function La(e,t){return typeof t=="function"?t(e):t}function _n(e){var t=Fe();return $c(t,ue,e)}function $c(e,t,a){var o=e.queue;if(o===null)throw Error(A(311));o.lastRenderedReducer=a;var l=e.baseQueue,i=o.pending;if(i!==null){if(l!==null){var r=l.next;l.next=i.next,i.next=r}t.baseQueue=l=i,o.pending=null}if(i=e.baseState,l===null)e.memoizedState=i;else{t=l.next;var n=r=null,s=null,u=t,d=!1;do{var p=u.lane&-536870913;if(p!==u.lane?(j&p)===p:(Xa&p)===p){var c=u.revertLane;if(c===0)s!==null&&(s=s.next={lane:0,revertLane:0,gesture:null,action:u.action,hasEagerState:u.hasEagerState,eagerState:u.eagerState,next:null}),p===Po&&(d=!0);else if((Xa&c)===c){u=u.next,c===Po&&(d=!0);continue}else p={lane:0,revertLane:u.revertLane,gesture:null,action:u.action,hasEagerState:u.hasEagerState,eagerState:u.eagerState,next:null},s===null?(n=s=p,r=i):s=s.next=p,F.lanes|=c,Eo|=c;p=u.action,Jo&&a(i,p),i=u.hasEagerState?u.eagerState:a(i,p)}else c={lane:p,revertLane:u.revertLane,gesture:u.gesture,action:u.action,hasEagerState:u.hasEagerState,eagerState:u.eagerState,next:null},s===null?(n=s=c,r=i):s=s.next=c,F.lanes|=p,Eo|=p;u=u.next}while(u!==null&&u!==t);if(s===null?r=i:s.next=n,!Wt(i,e.memoizedState)&&(Ke=!0,d&&(a=Xl,a!==null)))throw a;e.memoizedState=i,e.baseState=r,e.baseQueue=s,o.lastRenderedState=i}return l===null&&(o.lanes=0),[e.memoizedState,o.dispatch]}function $u(e){var t=Fe(),a=t.queue;if(a===null)throw Error(A(311));a.lastRenderedReducer=e;var o=a.dispatch,l=a.pending,i=t.memoizedState;if(l!==null){a.pending=null;var r=l=l.next;do i=e(i,r.action),r=r.next;while(r!==l);Wt(i,t.memoizedState)||(Ke=!0),t.memoizedState=i,t.baseQueue===null&&(t.baseState=i),a.lastRenderedState=i}return[i,o]}function dv(e,t,a){var o=F,l=Fe(),i=Q;if(i){if(a===void 0)throw Error(A(407));a=a()}else a=t();var r=!Wt((ue||l).memoizedState,a);if(r&&(l.memoizedState=a,Ke=!0),l=l.queue,em(hv.bind(null,o,l,e),[e]),e=l.getSnapshot!==t||r||Ie!==null&&(Ie.memoizedState.tag&1)!==0,ei(e?9:8,{destroy:void 0},gv.bind(null,o,l,a,t),null),e){if(o.flags|=2048,fe===null)throw Error(A(349));i||(Xa&127)!==0||pv(o,t,a)}return a}function pv(e,t,a){e.flags|=16384,e={getSnapshot:t,value:a},t=F.updateQueue,t===null?(t=ps(),F.updateQueue=t,t.stores=[e]):(a=t.stores,a===null?t.stores=[e]:a.push(e))}function gv(e,t,a,o){t.value=a,t.getSnapshot=o,vv(t)&&_v(e)}function hv(e,t,a){return a(function(){vv(t)&&_v(e)})}function vv(e){var t=e.getSnapshot;e=e.value;try{var a=t();return!Wt(e,a)}catch{return!0}}function _v(e){var t=ll(e,2);t!==null&&Ht(t,e,2)}function Qf(e){var t=Dt();if(typeof e=="function"){var a=e;if(e=a(),Jo){so(!0);try{a()}finally{so(!1)}}}return t.memoizedState=t.baseState=e,t.queue={pending:null,lanes:0,dispatch:null,lastRenderedReducer:La,lastRenderedState:e},t}function xv(e,t,a,o){return e.baseState=a,$c(e,ue,typeof o=="function"?o:La)}function bS(e,t,a,o,l){if(vs(e))throw Error(A(485));if(e=t.action,e!==null){var i={payload:l,action:e,next:null,isTransition:!0,status:"pending",value:null,reason:null,listeners:[],then:function(r){i.listeners.push(r)}};N.T!==null?a(!0):i.isTransition=!1,o(i),a=t.pending,a===null?(i.next=t.pending=i,yv(t,i)):(i.next=a.next,t.pending=a.next=i)}}function yv(e,t){var a=t.action,o=t.payload,l=e.state;if(t.isTransition){var i=N.T,r={};r.types=i!==null?i.types:null,N.T=r;try{var n=a(l,o),s=N.S;s!==null&&s(r,n),ng(e,t,n)}catch(u){qf(e,t,u)}finally{i!==null&&r.types!==null&&(i.types=r.types),N.T=i}}else try{i=a(l,o),ng(e,t,i)}catch(u){qf(e,t,u)}}function ng(e,t,a){a!==null&&typeof a=="object"&&typeof a.then=="function"?a.then(function(o){sg(e,t,o)},function(o){return qf(e,t,o)}):sg(e,t,a)}function sg(e,t,a){t.status="fulfilled",t.value=a,Sv(t),e.state=a,t=e.pending,t!==null&&(a=t.next,a===t?e.pending=null:(a=a.next,t.next=a,yv(e,a)))}function qf(e,t,a){var o=e.pending;if(e.pending=null,o!==null){o=o.next;do t.status="rejected",t.reason=a,Sv(t),t=t.next;while(t!==o)}e.action=null}function Sv(e){e=e.listeners;for(var t=0;t<e.length;t++)(0,e[t])()}function bv(e,t){return t}function ug(e,t){if(Q){var a=fe.formState;if(a!==null){e:{var o=F;if(Q){if(ve){t:{for(var l=ve,i=na;l.nodeType!==8;){if(!i){l=null;break t}if(l=sa(l.nextSibling),l===null){l=null;break t}}i=l.data,l=i==="F!"||i==="F"?l:null}if(l){ve=sa(l.nextSibling),o=l.data==="F!";break e}}Bo(o)}o=!1}o&&(t=a[0])}}return a=Dt(),a.memoizedState=a.baseState=t,o={pending:null,lanes:0,dispatch:null,lastRenderedReducer:bv,lastRenderedState:t},a.queue=o,a=Gv.bind(null,F,o),o.dispatch=a,o=Qf(!1),i=lm.bind(null,F,!1,o.queue),o=Dt(),l={state:t,dispatch:null,action:e,pending:null},o.queue=l,a=bS.bind(null,F,l,i,a),l.dispatch=a,o.memoizedState=e,[t,a,!1]}function fg(e){var t=Fe();return Av(t,ue,e)}function Av(e,t,a){if(t=$c(e,t,bv)[0],e=_n(La)[0],typeof t=="object"&&t!==null&&typeof t.then=="function")try{var o=Br(t)}catch(r){throw r===mi?ds:r}else o=t;t=Fe();var l=t.queue,i=l.dispatch;return a!==t.memoizedState&&(F.flags|=2048,ei(9,{destroy:void 0},AS.bind(null,l,a),null)),[o,i,e]}function AS(e,t){e.action=t}function cg(e){var t=Fe(),a=ue;if(a!==null)return Av(t,a,e);Fe(),t=t.memoizedState,a=Fe();var o=a.queue.dispatch;return a.memoizedState=e,[t,o,!1]}function ei(e,t,a,o){return e={tag:e,create:a,deps:o,inst:t,next:null},t=F.updateQueue,t===null&&(t=ps(),F.updateQueue=t),a=t.lastEffect,a===null?t.lastEffect=e.next=e:(o=a.next,a.next=e,e.next=o,t.lastEffect=e),e}function Cv(){return Fe().memoizedState}function xn(e,t,a,o){var l=Dt();F.flags|=e,l.memoizedState=ei(1|t,{destroy:void 0},a,o===void 0?null:o)}function hs(e,t,a,o){var l=Fe();o=o===void 0?null:o;var i=l.memoizedState.inst;ue!==null&&o!==null&&jc(o,ue.memoizedState.deps)?l.memoizedState=ei(t,i,a,o):(F.flags|=e,l.memoizedState=ei(1|t,i,a,o))}function mg(e,t){xn(8390656,8,e,t)}function em(e,t){hs(2048,8,e,t)}function CS(e){F.flags|=4;var t=F.updateQueue;if(t===null)t=ps(),F.updateQueue=t,t.events=[e];else{var a=t.events;a===null?t.events=[e]:a.push(e)}}function wv(e){var t=Fe().memoizedState;return CS({ref:t,nextImpl:e}),function(){if((te&2)!==0)throw Error(A(440));return t.impl.apply(void 0,arguments)}}function Bv(e,t){return hs(4,2,e,t)}function zv(e,t){return hs(4,4,e,t)}function Ov(e,t){if(typeof t=="function"){e=e();var a=t(e);return function(){typeof a=="function"?a():t(null)}}if(t!=null)return e=e(),t.current=e,function(){t.current=null}}function Ev(e,t,a){a=a!=null?a.concat([e]):null,hs(4,4,Ov.bind(null,t,e),a)}function tm(){}function Uv(e,t){var a=Fe();t=t===void 0?null:t;var o=a.memoizedState;return t!==null&&jc(t,o[1])?o[0]:(a.memoizedState=[e,t],e)}function Tv(e,t){var a=Fe();t=t===void 0?null:t;var o=a.memoizedState;if(t!==null&&jc(t,o[1]))return o[0];if(o=e(),Jo){so(!0);try{e()}finally{so(!1)}}return a.memoizedState=[o,t],o}function am(e,t,a){return a===void 0||(Xa&1073741824)!==0&&(j&261930)===0?e.memoizedState=t:(e.memoizedState=a,e=A1(),F.lanes|=e,Eo|=e,a)}function Mv(e,t,a,o){return Wt(a,t)?a:zo.current!==null?(e=am(e,a,o),Wt(e,t)||(Ke=!0),e):(Xa&106)===0||(Xa&1073741824)!==0&&(j&261930)===0?(Ke=!0,e.memoizedState=a):(e=A1(),F.lanes|=e,Eo|=e,t)}function Dv(e,t,a,o,l){var i=ae.p;ae.p=i!==0&&8>i?i:8;var r=N.T,n={};n.types=r!==null?r.types:null,N.T=n,lm(e,!1,t,a);try{var s=l(),u=N.S;if(u!==null&&u(n,s),s!==null&&typeof s=="object"&&typeof s.then=="function"){var d=xS(s,o);Wi(e,t,d,Pt(e))}else Wi(e,t,o,Pt(e))}catch(p){Wi(e,t,{then:function(){},status:"rejected",reason:p},Pt())}finally{ae.p=i,r!==null&&n.types!==null&&(r.types=n.types),N.T=r}}function wS(){}function Xf(e,t,a,o){if(e.tag!==5)throw Error(A(476));var l=Rv(e).queue;Dv(e,l,t,Qo,a===null?wS:function(){return Vv(e),a(o)})}function Rv(e){var t=e.memoizedState;if(t!==null)return t;t={memoizedState:Qo,baseState:Qo,baseQueue:null,queue:{pending:null,lanes:0,dispatch:null,lastRenderedReducer:La,lastRenderedState:Qo},next:null};var a={};return t.next={memoizedState:a,baseState:a,baseQueue:null,queue:{pending:null,lanes:0,dispatch:null,lastRenderedReducer:La,lastRenderedState:a},next:null},e.memoizedState=t,e=e.alternate,e!==null&&(e.memoizedState=t),t}function Vv(e){var t=Rv(e);t.next===null&&(t=e.alternate.memoizedState),Wi(e,t.next.queue,{},Pt())}function om(){return ht(ni)}function Nv(){return Fe().memoizedState}function Yv(){return Fe().memoizedState}function BS(e){for(var t=e.return;t!==null;){switch(t.tag){case 24:case 3:var a=Pt();e=vo(a);var o=_o(t,e,a);o!==null&&(Ht(o,t,a),Ki(o,t,a)),t={cache:kc()},e.payload=t;return}t=t.return}}function zS(e,t,a){var o=Pt();a={lane:o,revertLane:0,gesture:null,action:a,hasEagerState:!1,eagerState:null,next:null},vs(e)?Hv(t,a):(a=Gc(e,t,a,o),a!==null&&(Ht(a,e,o),Fv(a,t,o)))}function Gv(e,t,a){var o=Pt();Wi(e,t,a,o)}function Wi(e,t,a,o){var l={lane:o,revertLane:0,gesture:null,action:a,hasEagerState:!1,eagerState:null,next:null};if(vs(e))Hv(t,l);else{var i=e.alternate;if(e.lanes===0&&(i===null||i.lanes===0)&&(i=t.lastRenderedReducer,i!==null))try{var r=t.lastRenderedState,n=i(r,a);if(l.hasEagerState=!0,l.eagerState=n,Wt(n,r))return cs(e,t,l,0),fe===null&&fs(),!1}catch{}if(a=Gc(e,t,l,o),a!==null)return Ht(a,e,o),Fv(a,t,o),!0}return!1}function lm(e,t,a,o){if(o={lane:2,revertLane:gm(),gesture:null,action:o,hasEagerState:!1,eagerState:null,next:null},vs(e)){if(t)throw Error(A(479))}else t=Gc(e,a,o,2),t!==null&&Ht(t,e,2)}function vs(e){var t=e.alternate;return e===F||t!==null&&t===F}function Hv(e,t){Il=qn=!0;var a=e.pending;a===null?t.next=t:(t.next=a.next,a.next=t),e.pending=t}function Fv(e,t,a){if((a&4194048)!==0){var o=t.lanes;o&=e.pendingLanes,a|=o,t.lanes=a,Ch(e,a)}}var Ln={readContext:ht,use:gs,useCallback:De,useContext:De,useEffect:De,useImperativeHandle:De,useLayoutEffect:De,useInsertionEffect:De,useMemo:De,useReducer:De,useRef:De,useState:De,useDebugValue:De,useDeferredValue:De,useTransition:De,useSyncExternalStore:De,useId:De,useHostTransitionStatus:De,useFormState:De,useActionState:De,useOptimistic:De,useMemoCache:De,useCacheRefresh:De,useEffectEvent:De},kv={readContext:ht,use:gs,useCallback:function(e,t){return Dt().memoizedState=[e,t===void 0?null:t],e},useContext:ht,useEffect:mg,useImperativeHandle:function(e,t,a){a=a!=null?a.concat([e]):null,xn(4194308,4,Ov.bind(null,t,e),a)},useLayoutEffect:function(e,t){return xn(4194308,4,e,t)},useInsertionEffect:function(e,t){xn(4,2,e,t)},useMemo:function(e,t){var a=Dt();t=t===void 0?null:t;var o=e();if(Jo){so(!0);try{e()}finally{so(!1)}}return a.memoizedState=[o,t],o},useReducer:function(e,t,a){var o=Dt();if(a!==void 0){var l=a(t);if(Jo){so(!0);try{a(t)}finally{so(!1)}}}else l=t;return o.memoizedState=o.baseState=l,e={pending:null,lanes:0,dispatch:null,lastRenderedReducer:e,lastRenderedState:l},o.queue=e,e=e.dispatch=zS.bind(null,F,e),[o.memoizedState,e]},useRef:function(e){var t=Dt();return e={current:e},t.memoizedState=e},useState:function(e){e=Qf(e);var t=e.queue,a=Gv.bind(null,F,t);return t.dispatch=a,[e.memoizedState,a]},useDebugValue:tm,useDeferredValue:function(e,t){var a=Dt();return am(a,e,t)},useTransition:function(){var e=Qf(!1);return e=Dv.bind(null,F,e.queue,!0,!1),Dt().memoizedState=e,[!1,e]},useSyncExternalStore:function(e,t,a){var o=F,l=Dt();if(Q){if(a===void 0)throw Error(A(407));a=a()}else{if(a=t(),fe===null)throw Error(A(349));(j&127)!==0||pv(o,t,a)}l.memoizedState=a;var i={value:a,getSnapshot:t};return l.queue=i,mg(hv.bind(null,o,i,e),[e]),o.flags|=2048,ei(9,{destroy:void 0},gv.bind(null,o,i,a,t),null),a},useId:function(){var e=Dt(),t=fe.identifierPrefix;if(Q){var a=za,o=Ba;a=(o&~(1<<32-Zt(o)-1)).toString(32)+a,t="_"+t+"R_"+a,a=Xn++,0<a&&(t+="H"+a.toString(32)),t+="_"}else a=yS++,t="_"+t+"r_"+a.toString(32)+"_";return e.memoizedState=t},useHostTransitionStatus:om,useFormState:ug,useActionState:ug,useOptimistic:function(e){var t=Dt();t.memoizedState=t.baseState=e;var a={pending:null,lanes:0,dispatch:null,lastRenderedReducer:null,lastRenderedState:null};return t.queue=a,t=lm.bind(null,F,!0,a),a.dispatch=t,[e,t]},useMemoCache:Jc,useCacheRefresh:function(){return Dt().memoizedState=BS.bind(null,F)},useEffectEvent:function(e){var t=Dt(),a={impl:e};return t.memoizedState=a,function(){if((te&2)!==0)throw Error(A(440));return a.impl.apply(void 0,arguments)}}},Qv={readContext:ht,use:gs,useCallback:Uv,useContext:ht,useEffect:em,useImperativeHandle:Ev,useInsertionEffect:Bv,useLayoutEffect:zv,useMemo:Tv,useReducer:_n,useRef:Cv,useState:function(){return _n(La)},useDebugValue:tm,useDeferredValue:function(e,t){var a=Fe();return Mv(a,ue.memoizedState,e,t)},useTransition:function(){var e=_n(La)[0],t=Fe().memoizedState;return[typeof e=="boolean"?e:Br(e),t]},useSyncExternalStore:dv,useId:Nv,useHostTransitionStatus:om,useFormState:fg,useActionState:fg,useOptimistic:function(e,t){var a=Fe();return xv(a,ue,e,t)},useMemoCache:Jc,useCacheRefresh:Yv,useEffectEvent:wv},OS={readContext:ht,use:gs,useCallback:Uv,useContext:ht,useEffect:em,useImperativeHandle:Ev,useInsertionEffect:Bv,useLayoutEffect:zv,useMemo:Tv,useReducer:$u,useRef:Cv,useState:function(){return $u(La)},useDebugValue:tm,useDeferredValue:function(e,t){var a=Fe();return ue===null?am(a,e,t):Mv(a,ue.memoizedState,e,t)},useTransition:function(){var e=$u(La)[0],t=Fe().memoizedState;return[typeof e=="boolean"?e:Br(e),t]},useSyncExternalStore:dv,useId:Nv,useHostTransitionStatus:om,useFormState:cg,useActionState:cg,useOptimistic:function(e,t){var a=Fe();return ue!==null?xv(a,ue,e,t):(a.baseState=e,[e,a.queue.dispatch])},useMemoCache:Jc,useCacheRefresh:Yv,useEffectEvent:wv};function ef(e,t,a,o){t=e.memoizedState,a=a(o,t),a=a==null?t:ce({},t,a),e.memoizedState=a,e.lanes===0&&(e.updateQueue.baseState=a)}var Lf={enqueueSetState:function(e,t,a){e=e._reactInternals;var o=Pt(),l=vo(o);l.payload=t,a!=null&&(l.callback=a),t=_o(e,l,o),t!==null&&(Ht(t,e,o),Ki(t,e,o))},enqueueReplaceState:function(e,t,a){e=e._reactInternals;var o=Pt(),l=vo(o);l.tag=1,l.payload=t,a!=null&&(l.callback=a),t=_o(e,l,o),t!==null&&(Ht(t,e,o),Ki(t,e,o))},enqueueForceUpdate:function(e,t){e=e._reactInternals;var a=Pt(),o=vo(a);o.tag=2,t!=null&&(o.callback=t),t=_o(e,o,a),t!==null&&(Ht(t,e,a),Ki(t,e,a))}};function dg(e,t,a,o,l,i,r){return e=e.stateNode,typeof e.shouldComponentUpdate=="function"?e.shouldComponentUpdate(o,i,r):t.prototype&&t.prototype.isPureReactComponent?!rr(a,o)||!rr(l,i):!0}function pg(e,t,a,o){e=t.state,typeof t.componentWillReceiveProps=="function"&&t.componentWillReceiveProps(a,o),typeof t.UNSAFE_componentWillReceiveProps=="function"&&t.UNSAFE_componentWillReceiveProps(a,o),t.state!==e&&Lf.enqueueReplaceState(t,t.state,null)}function $o(e,t){var a=t;if("ref"in t){a={};for(var o in t)o!=="ref"&&(a[o]=t[o])}if(e=e.defaultProps){a===t&&(a=ce({},a));for(var l in e)a[l]===void 0&&(a[l]=e[l])}return a}function qv(e){Vn(e)}function Xv(e){console.error(e)}function Lv(e){Vn(e)}function In(e,t){try{var a=e.onUncaughtError;a(t.value,{componentStack:t.stack})}catch(o){setTimeout(function(){throw o})}}function gg(e,t,a){try{var o=e.onCaughtError;o(a.value,{componentStack:a.stack,errorBoundary:t.tag===1?t.stateNode:null})}catch(l){setTimeout(function(){throw l})}}function If(e,t,a){return a=vo(a),a.tag=3,a.payload={element:null},a.callback=function(){In(e,t)},a}function Iv(e){return e=vo(e),e.tag=3,e}function jv(e,t,a,o){var l=a.type.getDerivedStateFromError;if(typeof l=="function"){var i=o.value;e.payload=function(){return l(i)},e.callback=function(){gg(t,a,o)}}var r=a.stateNode;r!==null&&typeof r.componentDidCatch=="function"&&(e.callback=function(){gg(t,a,o),typeof l!="function"&&(So===null?So=new Set([this]):So.add(this));var n=o.stack;this.componentDidCatch(o.value,{componentStack:n!==null?n:""})})}function ES(e,t,a,o,l){if(a.flags|=32768,o!==null&&typeof o=="object"&&typeof o.then=="function"){if(t=a.alternate,t!==null&&Ko(t,a,l,!0),a=yt.current,a!==null){switch(a.tag){case 31:case 13:case 19:return Bt===null?es():a.alternate===null&&Re===0&&(Re=3),a.flags&=-257,a.flags|=65536,a.lanes=l,o===Fn?a.flags|=16384:(t=a.updateQueue,t===null?a.updateQueue=new Set([o]):t.add(o),sf(e,o,l)),!1;case 22:return a.flags|=65536,o===Fn?a.flags|=16384:(t=a.updateQueue,t===null?(t={transitions:null,markerInstances:null,retryQueue:new Set([o])},a.updateQueue=t):(a=t.retryQueue,a===null?t.retryQueue=new Set([o]):a.add(o)),sf(e,o,l)),!1}throw Error(A(435,a.tag))}return sf(e,o,l),es(),!1}if(Q)return t=yt.current,t!==null?((t.flags&65536)===0&&(t.flags|=256),t.flags|=65536,t.lanes=l,o!==Rf&&(e=Error(A(422),{cause:o}),sr(ra(e,a)))):(o!==Rf&&(t=Error(A(423),{cause:o}),sr(ra(t,a))),e=e.current.alternate,e.flags|=65536,l&=-l,e.lanes|=l,o=ra(o,a),l=If(e.stateNode,o,l),Ju(e,l),Re!==4&&(Re=2)),!1;var i=Error(A(520),{cause:o});if(i=ra(i,a),tr===null?tr=[i]:tr.push(i),Re!==4&&(Re=2),t===null)return!0;o=ra(o,a),a=t;do{switch(a.tag){case 3:return a.flags|=65536,e=l&-l,a.lanes|=e,e=If(a.stateNode,o,e),Ju(a,e),!1;case 1:if(t=a.type,i=a.stateNode,(a.flags&128)===0&&(typeof t.getDerivedStateFromError=="function"||i!==null&&typeof i.componentDidCatch=="function"&&(So===null||!So.has(i))))return a.flags|=65536,l&=-l,a.lanes|=l,l=Iv(l),jv(l,e,a,o),Ju(a,l),!1;break;case 22:if(a.memoizedState!==null)return a.flags|=65536,!1}a=a.return}while(a!==null);return!1}var im=Error(A(461)),Ke=!1;function et(e,t,a,o){t.child=e===null?nv(t,null,a,o):Wo(t,e.child,a,o)}function hg(e,t,a,o,l){a=a.render;var i=t.ref;if("ref"in o){var r={};for(var n in o)n!=="ref"&&(r[n]=o[n])}else r=o;return Zo(t),o=Kc(e,t,a,r,i,l),n=Zc(),e!==null&&!Ke?(Pc(e,t,l),Ia(e,t,l)):(Q&&n&&ms(t),t.flags|=1,et(e,t,o,l),t.child)}function vg(e,t,a,o,l){if(e===null){var i=a.type;return typeof i=="function"&&!Hc(i)&&i.defaultProps===void 0&&a.compare===null?(t.tag=15,t.type=i,Kv(e,t,i,o,l)):(e=gn(a.type,null,o,t,t.mode,l),e.ref=t.ref,e.return=t,t.child=e)}if(i=e.child,!nm(e,l)){var r=i.memoizedProps;if(a=a.compare,a=a!==null?a:rr,a(r,o)&&e.ref===t.ref)return Ia(e,t,l)}return t.flags|=1,e=Fa(i,o),e.ref=t.ref,e.return=t,t.child=e}function Kv(e,t,a,o,l){if(e!==null){var i=e.memoizedProps;if(rr(i,o)&&e.ref===t.ref)if(Ke=!1,t.pendingProps=o=i,nm(e,l))(e.flags&131072)!==0&&(Ke=!0);else return t.lanes=e.lanes,Ia(e,t,l)}return jf(e,t,a,o,l)}function Zv(e,t,a,o){var l=o.children,i=e!==null?e.memoizedState:null;if(e===null&&t.stateNode===null&&(t.stateNode={_visibility:1,_pendingMarkers:null,_retryCache:null,_transitions:null}),o.mode==="hidden"){if((t.flags&128)!==0){if(i=i!==null?i.baseLanes|a:a,e!==null){for(o=t.child=e.child,l=0;o!==null;)l=l|o.lanes|o.childLanes,o=o.sibling;o=l&~i}else o=0,t.child=null;return _g(e,t,i,a,o)}if((a&536870912)!==0)t.memoizedState={baseLanes:0,cachePool:null},e!==null&&vn(t,i!==null?i.cachePool:null),i!==null?rg(t,i):Ff(),fv(t);else return o=t.lanes=536870912,_g(e,t,i!==null?i.baseLanes|a:a,a,o)}else i!==null?(vn(t,i.cachePool),rg(t,i),yo(),t.memoizedState=null):(e!==null&&vn(t,null),Ff(),yo());return et(e,t,l,a),t.child}function Ji(e,t){return e!==null&&e.tag===22||t.stateNode!==null||(t.stateNode={_visibility:1,_pendingMarkers:null,_retryCache:null,_transitions:null}),t.sibling}function _g(e,t,a,o,l){var i=Qc();return i=i===null?null:{parent:je._currentValue,pool:i},t.memoizedState={baseLanes:a,cachePool:i},e!==null&&vn(t,null),Ff(),fv(t),e!==null&&Ko(e,t,o,!0),t.childLanes=l,null}function yn(e,t){return t=_s({mode:t.mode,children:t.children},e.mode),t.ref=e.ref,e.child=t,t.return=e,t}function xg(e,t,a){return Wo(t,e.child,null,a),e=yn(t,t.pendingProps),e.flags|=2,Xt(t),t.memoizedState=null,e}function US(e,t,a){var o=t.pendingProps,l=(t.flags&128)!==0;if(t.flags&=-129,e===null){if(Q){if(o.mode==="hidden")return e=yn(t,o),t.lanes=536870912,e.memoizedState={baseLanes:0,cachePool:null},Ji(null,e);if(kf(t),(e=ve)?(e=Z1(e,na),e=e!==null&&e.data==="&"?e:null,e!==null&&(t.memoizedState={dehydrated:e,treeContext:wo!==null?{id:Ba,overflow:za}:null,retryLane:536870912,hydrationErrors:null},a=ev(e),a.return=t,t.child=a,ft=t,ve=null)):e=null,e===null)throw Bo(t);return t.lanes=536870912,null}return yn(t,o)}var i=e.memoizedState;if(i!==null){var r=i.dehydrated;if(kf(t),l)if(t.flags&256)t.flags&=-257,t=xg(e,t,a);else if(t.memoizedState!==null)t.child=e.child,t.flags|=128,t=null;else throw Error(A(558));else if(Ke||Ko(e,t,a,!1),l=(a&e.childLanes)!==0,Ke||l){if(zo.current===null){if(o=fe,o!==null&&(r=wh(o,a),r!==0&&r!==i.retryLane))throw i.retryLane=r,ll(e,r),Ht(o,e,r),im;es()}t=xg(e,t,a)}else e=i.treeContext,ve=sa(r.nextSibling),ft=t,Q=!0,ho=null,na=!1,e!==null&&av(t,e),t=yn(t,o),t.flags|=134221824;return t}return e=Fa(e.child,{mode:o.mode,children:o.children}),e.ref=t.ref,t.child=e,e.return=t,e}function Bl(e,t){var a=t.ref;if(a===null)e!==null&&e.ref!==null&&(t.flags|=4194816);else{if(typeof a!="function"&&typeof a!="object")throw Error(A(284));(e===null||e.ref!==a)&&(t.flags|=4194816)}}function jf(e,t,a,o,l){return Zo(t),a=Kc(e,t,a,o,void 0,l),o=Zc(),e!==null&&!Ke?(Pc(e,t,l),Ia(e,t,l)):(Q&&o&&ms(t),t.flags|=1,et(e,t,a,l),t.child)}function yg(e,t,a,o,l,i){return Zo(t),t.updateQueue=null,a=mv(t,o,a,l),cv(e),o=Zc(),e!==null&&!Ke?(Pc(e,t,i),Ia(e,t,i)):(Q&&o&&ms(t),t.flags|=1,et(e,t,a,i),t.child)}function Sg(e,t,a,o,l){if(Zo(t),t.stateNode===null){var i=Yl,r=a.contextType;typeof r=="object"&&r!==null&&(i=ht(r)),i=new a(o,i),t.memoizedState=i.state!==null&&i.state!==void 0?i.state:null,i.updater=Lf,t.stateNode=i,i._reactInternals=t,i=t.stateNode,i.props=o,i.state=t.memoizedState,i.refs={},Xc(t),r=a.contextType,i.context=typeof r=="object"&&r!==null?ht(r):Yl,i.state=t.memoizedState,r=a.getDerivedStateFromProps,typeof r=="function"&&(ef(t,a,r,o),i.state=t.memoizedState),typeof a.getDerivedStateFromProps=="function"||typeof i.getSnapshotBeforeUpdate=="function"||typeof i.UNSAFE_componentWillMount!="function"&&typeof i.componentWillMount!="function"||(r=i.state,typeof i.componentWillMount=="function"&&i.componentWillMount(),typeof i.UNSAFE_componentWillMount=="function"&&i.UNSAFE_componentWillMount(),r!==i.state&&Lf.enqueueReplaceState(i,i.state,null),Pi(t,o,i,l),Zi(),i.state=t.memoizedState),typeof i.componentDidMount=="function"&&(t.flags|=4194308),o=!0}else if(e===null){i=t.stateNode;var n=t.memoizedProps,s=$o(a,n);i.props=s;var u=i.context,d=a.contextType;r=Yl,typeof d=="object"&&d!==null&&(r=ht(d));var p=a.getDerivedStateFromProps;d=typeof p=="function"||typeof i.getSnapshotBeforeUpdate=="function",n=t.pendingProps!==n,d||typeof i.UNSAFE_componentWillReceiveProps!="function"&&typeof i.componentWillReceiveProps!="function"||(n||u!==r)&&pg(t,i,o,r),ro=!1;var c=t.memoizedState;i.state=c,Pi(t,o,i,l),Zi(),u=t.memoizedState,n||c!==u||ro?(typeof p=="function"&&(ef(t,a,p,o),u=t.memoizedState),(s=ro||dg(t,a,s,o,c,u,r))?(d||typeof i.UNSAFE_componentWillMount!="function"&&typeof i.componentWillMount!="function"||(typeof i.componentWillMount=="function"&&i.componentWillMount(),typeof i.UNSAFE_componentWillMount=="function"&&i.UNSAFE_componentWillMount()),typeof i.componentDidMount=="function"&&(t.flags|=4194308)):(typeof i.componentDidMount=="function"&&(t.flags|=4194308),t.memoizedProps=o,t.memoizedState=u),i.props=o,i.state=u,i.context=r,o=s):(typeof i.componentDidMount=="function"&&(t.flags|=4194308),o=!1)}else{i=t.stateNode,Gf(e,t),r=t.memoizedProps,d=$o(a,r),i.props=d,p=t.pendingProps,c=i.context,u=a.contextType,s=Yl,typeof u=="object"&&u!==null&&(s=ht(u)),n=a.getDerivedStateFromProps,(u=typeof n=="function"||typeof i.getSnapshotBeforeUpdate=="function")||typeof i.UNSAFE_componentWillReceiveProps!="function"&&typeof i.componentWillReceiveProps!="function"||(r!==p||c!==s)&&pg(t,i,o,s),ro=!1,c=t.memoizedState,i.state=c,Pi(t,o,i,l),Zi();var h=t.memoizedState;r!==p||c!==h||ro||e!==null&&e.dependencies!==null&&Hn(e.dependencies)?(typeof n=="function"&&(ef(t,a,n,o),h=t.memoizedState),(d=ro||dg(t,a,d,o,c,h,s)||e!==null&&e.dependencies!==null&&Hn(e.dependencies))?(u||typeof i.UNSAFE_componentWillUpdate!="function"&&typeof i.componentWillUpdate!="function"||(typeof i.componentWillUpdate=="function"&&i.componentWillUpdate(o,h,s),typeof i.UNSAFE_componentWillUpdate=="function"&&i.UNSAFE_componentWillUpdate(o,h,s)),typeof i.componentDidUpdate=="function"&&(t.flags|=4),typeof i.getSnapshotBeforeUpdate=="function"&&(t.flags|=1024)):(typeof i.componentDidUpdate!="function"||r===e.memoizedProps&&c===e.memoizedState||(t.flags|=4),typeof i.getSnapshotBeforeUpdate!="function"||r===e.memoizedProps&&c===e.memoizedState||(t.flags|=1024),t.memoizedProps=o,t.memoizedState=h),i.props=o,i.state=h,i.context=s,o=d):(typeof i.componentDidUpdate!="function"||r===e.memoizedProps&&c===e.memoizedState||(t.flags|=4),typeof i.getSnapshotBeforeUpdate!="function"||r===e.memoizedProps&&c===e.memoizedState||(t.flags|=1024),o=!1)}return i=o,Bl(e,t),o=(t.flags&128)!==0,i||o?(i=t.stateNode,a=o&&typeof a.getDerivedStateFromError!="function"?null:i.render(),t.flags|=1,e!==null&&o?(t.child=Wo(t,e.child,null,l),t.child=Wo(t,null,a,l)):et(e,t,a,l),t.memoizedState=i.state,e=t.child):e=Ia(e,t,l),e}function bg(e,t,a,o){return jo(),t.flags|=256,et(e,t,a,o),t.child}var Kf={dehydrated:null,treeContext:null,retryLane:0,hydrationErrors:null};function Zf(e){return{baseLanes:e,cachePool:lv()}}function Pf(e,t,a){return e=e!==null?e.childLanes&~a:0,t&&(e|=It),e}function Pv(e,t,a){var o=t.pendingProps,l=!1,i=(t.flags&128)!==0,r;if((r=i)||(r=e!==null&&e.memoizedState===null?!1:(_t.current&2)!==0),r&&(l=!0,t.flags&=-129),r=(t.flags&32)!==0,t.flags&=-33,e===null){if(Q){if(l?xo(t):yo(),(e=ve)?(e=Z1(e,na),e=e!==null&&e.data!=="&"?e:null,e!==null&&(t.memoizedState={dehydrated:e,treeContext:wo!==null?{id:Ba,overflow:za}:null,retryLane:536870912,hydrationErrors:null},a=ev(e),a.return=t,t.child=a,ft=t,ve=null)):e=null,e===null)throw Bo(t);return xm(e)?t.lanes=32:t.lanes=536870912,null}return i=o.children,o=o.fallback,l?(yo(),l=t.mode,i=_s({mode:"hidden",children:i},l),o=qo(o,l,a,null),i.return=t,o.return=t,i.sibling=o,t.child=i,o=t.child,o.memoizedState=Zf(a),o.childLanes=Pf(e,r,a),t.memoizedState=Kf,Ji(null,o)):(xo(t),rm(t,i))}var n=e.memoizedState;if(n!==null){var s=n.dehydrated;if(s!==null)return TS(e,t,i,r,o,s,n,a)}return l?(yo(),l=o.fallback,i=t.mode,n=e.child,s=n.sibling,o=Fa(n,{mode:"hidden",children:o.children}),o.subtreeFlags=n.subtreeFlags&1206910976,s!==null?l=Fa(s,l):(l=qo(l,i,a,null),l.flags|=2),l.return=t,o.return=t,o.sibling=l,t.child=o,Ji(null,o),o=t.child,l=e.child.memoizedState,l===null?l=Zf(a):(i=l.cachePool,i!==null?(n=je._currentValue,i=i.parent!==n?{parent:n,pool:n}:i):i=lv(),l={baseLanes:l.baseLanes|a,cachePool:i}),o.memoizedState=l,o.childLanes=Pf(e,r,a),t.memoizedState=Kf,Ji(e.child,o)):(xo(t),a=e.child,e=a.sibling,a=Fa(a,{mode:"visible",children:o.children}),a.return=t,a.sibling=null,e!==null&&(r=t.deletions,r===null?(t.deletions=[e],t.flags|=16):r.push(e)),t.child=a,t.memoizedState=null,a)}function rm(e,t){return t=_s({mode:"visible",children:t},e.mode),t.return=e,e.child=t}function _s(e,t){return e=Gt(22,e,null,t),e.lanes=0,e}function en(e,t,a){return Wo(t,e.child,null,a),e=rm(t,t.pendingProps.children),e.flags|=2,t.memoizedState=null,e}function TS(e,t,a,o,l,i,r,n){if(a)return t.flags&256?(xo(t),t.flags&=-257,en(e,t,n)):t.memoizedState!==null?(yo(),t.child=e.child,t.flags|=128,null):(yo(),i=l.fallback,r=t.mode,l=_s({mode:"visible",children:l.children},r),i=qo(i,r,n,null),i.flags|=2,l.return=t,i.return=t,l.sibling=i,t.child=l,Wo(t,e.child,null,n),l=t.child,l.memoizedState=Zf(n),l.childLanes=Pf(e,o,n),t.memoizedState=Kf,Ji(null,l));if(xo(t),xm(i)){if(o=i.nextSibling&&i.nextSibling.dataset,o)var s=o.dgst;return o=s,o!==""&&(l=Error(A(419)),l.stack="",l.digest=o,sr({value:l,source:null,stack:null})),en(e,t,n)}if(Ke||Ko(e,t,n,!1),o=(n&e.childLanes)!==0,Ke||o){if(zo.current!==null)return en(e,t,n);if(o=fe,o!==null&&(l=wh(o,n),l!==0&&l!==r.retryLane))throw r.retryLane=l,ll(e,l),Ht(o,e,l),im;return Sc(i)||es(),en(e,t,n)}return Sc(i)?(t.flags|=192,t.child=e.child,null):(e=r.treeContext,ve=sa(i.nextSibling),ft=t,Q=!0,ho=null,na=!1,e!==null&&av(t,e),t=rm(t,l.children),t.flags|=134221824,t)}function Ag(e,t,a){e.lanes|=t;var o=e.alternate;o!==null&&(o.lanes|=t),hn(e.return,t,a)}function Cg(e){for(var t=null;e!==null;){var a=e.alternate;a!==null&&Qn(a)===null&&(t=e),e=e.sibling}return t}function tn(e,t,a,o,l,i){var r=e.memoizedState;r===null?e.memoizedState={isBackwards:t,rendering:null,renderingStartTime:0,last:o,tail:a,tailMode:l,treeForkCount:i}:(r.isBackwards=t,r.rendering=null,r.renderingStartTime=0,r.last=o,r.tail=a,r.tailMode=l,r.treeForkCount=i)}function tf(e){var t=e.child;for(e.child=null;t!==null;){var a=t.sibling;t.sibling=e.child,e.child=t,t=a}}function Wf(e,t,a){var o=t.pendingProps,l=o.revealOrder,i=o.tail;o=o.children;var r=_t.current;if(t.flags&128)return fr(t,r),null;var n=(r&2)!==0;if(n?(r=r&1|2,t.flags|=128):r&=1,fr(t,r),l==="backwards"&&e!==null?(tf(e),et(e,t,o,a),tf(e)):et(e,t,o,a),o=Q?nr:0,!n&&e!==null&&(e.flags&128)!==0)e:for(e=t.child;e!==null;){if(e.tag===13)e.memoizedState!==null&&Ag(e,a,t);else if(e.tag===19)Ag(e,a,t);else if(e.child!==null){e.child.return=e,e=e.child;continue}if(e===t)break e;for(;e.sibling===null;){if(e.return===null||e.return===t)break e;e=e.return}e.sibling.return=e.return,e=e.sibling}switch(l){case"backwards":a=Cg(t.child),a===null?(l=t.child,t.child=null):(l=a.sibling,a.sibling=null,tf(t)),tn(t,!0,l,null,i,o);break;case"unstable_legacy-backwards":for(a=null,l=t.child,t.child=null;l!==null;){if(e=l.alternate,e!==null&&Qn(e)===null){t.child=l;break}e=l.sibling,l.sibling=a,a=l,l=e}tn(t,!0,a,null,i,o);break;case"together":tn(t,!1,null,null,void 0,o);break;case"independent":t.memoizedState=null;break;default:a=Cg(t.child),a===null?(l=t.child,t.child=null):(l=a.sibling,a.sibling=null),tn(t,!1,l,a,i,o)}return t.child}function wg(e,t,a){var o=t.pendingProps;return fo(t,t.type,o.value),et(e,t,o.children,a),t.child}function Ia(e,t,a){if(e!==null&&(t.dependencies=e.dependencies),Eo|=t.lanes,(a&t.childLanes)===0)if(e!==null){if(Ko(e,t,a,!1),(a&t.childLanes)===0)return null}else return null;if(e!==null&&t.child!==e.child)throw Error(A(153));if(t.child!==null){for(e=t.child,a=Fa(e,e.pendingProps),t.child=a,a.return=t;e.sibling!==null;)e=e.sibling,a=a.sibling=Fa(e,e.pendingProps),a.return=t;a.sibling=null}return t.child}function nm(e,t){return(e.lanes&t)!==0?!0:(e=e.dependencies,!!(e!==null&&Hn(e)))}function MS(e,t,a){switch(t.tag){case 3:Tn(t,t.stateNode.containerInfo),fo(t,je,e.memoizedState.cache),jo();break;case 27:case 5:Cf(t);break;case 4:Tn(t,t.stateNode.containerInfo);break;case 10:fo(t,t.type,t.memoizedProps.value);break;case 31:if(t.memoizedState!==null)return t.flags|=128,kf(t),null;break;case 13:var o=t.memoizedState;if(o!==null){if(o.dehydrated!==null)return xo(t),t.flags|=128,null;o=Ko(e,t,a,!1);var l=t.child.childLanes;return o||(a&l)!==0?Pv(e,t,a):(xo(t),e=Ia(e,t,a),e!==null?e.sibling:null)}xo(t);break;case 19:if(t.flags&128)return Wf(e,t,a);if(l=(e.flags&128)!==0,o=(a&t.childLanes)!==0,o||(Ko(e,t,a,!1),o=(a&t.childLanes)!==0),l){if(o)return Wf(e,t,a);t.flags|=128}if(l=t.memoizedState,l!==null&&(l.rendering=null,l.tail=null,l.lastEffect=null),fr(t,_t.current),o)break;return null;case 22:return t.lanes=0,Zv(e,t,a,t.pendingProps);case 24:fo(t,je,e.memoizedState.cache)}return Ia(e,t,a)}function Wv(e,t,a){if(e!==null)if(e.memoizedProps!==t.pendingProps)Ke=!0;else{if(!nm(e,a)&&(t.flags&128)===0)return Ke=!1,MS(e,t,a);Ke=(e.flags&131072)!==0}else Ke=!1,Q&&(t.flags&1048576)!==0&&tv(t,nr,t.index);switch(t.lanes=0,t.tag){case 16:e:{var o=t.pendingProps;if(e=Go(t.elementType),t.type=e,typeof e=="function")Hc(e)?(o=$o(e,o),t.tag=1,t=Sg(null,t,e,o,a)):(t.tag=0,t=jf(null,t,e,o,a));else{if(e!=null){var l=e.$$typeof;if(l===Bc){t.tag=11,t=hg(null,t,e,o,a);break e}else if(l===zc){t.tag=14,t=vg(null,t,e,o,a);break e}else if(l===Ca){t.tag=10,t.type=e,t=wg(null,t,a);break e}}throw t=bf(e)||e,Error(A(306,t,""))}}return t;case 0:return jf(e,t,t.type,t.pendingProps,a);case 1:return o=t.type,l=$o(o,t.pendingProps),Sg(e,t,o,l,a);case 3:e:{if(Tn(t,t.stateNode.containerInfo),e===null)throw Error(A(387));o=t.pendingProps;var i=t.memoizedState;l=i.element,Gf(e,t),Pi(t,o,null,a);var r=t.memoizedState;if(o=r.cache,fo(t,je,o),o!==i.cache&&Nf(t,[je],a,!0),Zi(),o=r.element,i.isDehydrated)if(i={element:o,isDehydrated:!1,cache:r.cache},t.updateQueue.baseState=i,t.memoizedState=i,t.flags&256){t=bg(e,t,o,a);break e}else if(o!==l){l=ra(Error(A(424)),t),sr(l),t=bg(e,t,o,a);break e}else for(e=t.stateNode.containerInfo,e.nodeType===9?e=e.body:e=e.nodeName==="HTML"?e.ownerDocument.body:e,ve=sa(e.firstChild),ft=t,Q=!0,ho=null,na=!0,a=nv(t,null,o,a),t.child=a;a;)a.flags=a.flags&-3|134221824,a=a.sibling;else{if(jo(),o===l){t=Ia(e,t,a);break e}et(e,t,o,a)}t=t.child}return t;case 26:return Bl(e,t),e===null?(a=Jg(t.type,null,t.pendingProps,null))?t.memoizedState=a:Q||(t.stateNode=F1(t.type,t.pendingProps,go.current,t)):t.memoizedState=Jg(t.type,e.memoizedProps,t.pendingProps,e.memoizedState),null;case 27:return Cf(t),e===null&&Q&&(o=t.stateNode=P1(t.type,t.pendingProps,go.current),ft=t,na=!0,l=ve,To(t.type)?(bc=l,ve=sa(o.firstChild)):ve=l),et(e,t,t.pendingProps.children,a),Bl(e,t),e===null&&(t.flags|=4194304),t.child;case 5:return e===null&&Q&&((l=o=ve)&&(o=Cb(o,t.type,t.pendingProps,na),o!==null?(t.stateNode=o,ft=t,ve=sa(o.firstChild),na=!1,l=!0):l=!1),l||Bo(t)),Cf(t),l=t.type,i=t.pendingProps,r=e!==null?e.memoizedProps:null,o=i.children,_c(l,i)?o=null:r!==null&&_c(l,r)&&(t.flags|=32),t.memoizedState!==null&&(l=Kc(e,t,SS,null,null,a),ni._currentValue=l),Bl(e,t),et(e,t,o,a),t.child;case 6:return e===null&&Q&&((e=a=ve)&&(a=wb(a,t.pendingProps,na),a!==null?(t.stateNode=a,ft=t,ve=null,e=!0):e=!1),e||Bo(t)),null;case 13:return Pv(e,t,a);case 4:return Tn(t,t.stateNode.containerInfo),o=t.pendingProps,e===null?t.child=Wo(t,null,o,a):et(e,t,o,a),t.child;case 11:return hg(e,t,t.type,t.pendingProps,a);case 7:return o=t.pendingProps,Bl(e,t),et(e,t,o,a),t.child;case 8:return et(e,t,t.pendingProps.children,a),t.child;case 12:return et(e,t,t.pendingProps.children,a),t.child;case 10:return wg(e,t,a);case 9:return l=t.type._context,o=t.pendingProps.children,Zo(t),l=ht(l),o=o(l),t.flags|=1,et(e,t,o,a),t.child;case 14:return vg(e,t,t.type,t.pendingProps,a);case 15:return Kv(e,t,t.type,t.pendingProps,a);case 19:return Wf(e,t,a);case 31:return US(e,t,a);case 22:return Zv(e,t,a,t.pendingProps);case 24:return Zo(t),o=ht(je),e===null?(l=Qc(),l===null&&(l=fe,i=kc(),l.pooledCache=i,i.refCount++,i!==null&&(l.pooledCacheLanes|=a),l=i),t.memoizedState={parent:o,cache:l},Xc(t),fo(t,je,l)):((e.lanes&a)!==0&&(Gf(e,t),Pi(t,null,null,a),Zi()),l=e.memoizedState,i=t.memoizedState,l.parent!==o?(l={parent:o,cache:o},t.memoizedState=l,t.lanes===0&&(t.memoizedState=t.updateQueue.baseState=l),fo(t,je,o)):(o=i.cache,fo(t,je,o),o!==l.cache&&Nf(t,[je],a,!0))),et(e,t,t.pendingProps.children,a),t.child;case 30:return t.stateNode===null&&(t.stateNode={autoName:null,paired:null,clones:null,ref:null}),o=t.pendingProps,o.name!=null&&o.name!=="auto"?t.flags|=e===null?18882560:18874368:Q&&ms(t),e!==null&&e.memoizedProps.name!==o.name?t.flags|=4194816:Bl(e,t),et(e,t,o.children,a),t.child;case 29:throw t.pendingProps}throw Error(A(156,t.tag))}function Ya(e){e.flags|=4}function af(e,t,a,o,l){var i;if((i=(e.mode&32)!==0)&&(i=a===null?th(t,o):th(t,o)&&(o.src!==a.src||o.srcSet!==a.srcSet)),i){if(e.flags|=16777216,(l&335544128)===l)if(e.stateNode.complete)e.flags|=8192;else if(B1())e.flags|=8192;else throw Lo=Fn,qc}else e.flags&=-16777217}function Bg(e,t){if(t.type!=="stylesheet"||(t.state.loading&4)!==0)e.flags&=-16777217;else if(e.flags|=16777216,!e2(t))if(B1())e.flags|=8192;else throw Lo=Fn,qc}function an(e,t){t!==null&&(e.flags|=4),e.flags&16384&&(t=e.tag!==22?bh():536870912,e.lanes|=t,ti|=t)}function Vi(e,t){if(!Q)switch(e.tailMode){case"visible":break;case"collapsed":for(var a=e.tail,o=null;a!==null;)a.alternate!==null&&(o=a),a=a.sibling;o===null?t||e.tail===null?e.tail=null:e.tail.sibling=null:o.sibling=null;break;default:for(t=e.tail,a=null;t!==null;)t.alternate!==null&&(a=t),t=t.sibling;a===null?e.tail=null:a.sibling=null}}function he(e){var t=e.alternate!==null&&e.alternate.child===e.child,a=0,o=0;if(t)for(var l=e.child;l!==null;)a|=l.lanes|l.childLanes,o|=l.subtreeFlags&1206910976,o|=l.flags&1206910976,l.return=e,l=l.sibling;else for(l=e.child;l!==null;)a|=l.lanes|l.childLanes,o|=l.subtreeFlags,o|=l.flags,l.return=e,l=l.sibling;return e.subtreeFlags|=o,e.childLanes=a,t}function DS(e,t,a){var o=t.pendingProps;switch(Fc(t),t.tag){case 16:case 15:case 0:case 11:case 7:case 8:case 12:case 9:case 14:return he(t),null;case 1:return he(t),null;case 3:return a=t.stateNode,o=null,e!==null&&(o=e.memoizedState.cache),t.memoizedState.cache!==o&&(t.flags|=2048),ka(je),Wl(),a.pendingContext&&(a.context=a.pendingContext,a.pendingContext=null),(e===null||e.child===null)&&(Cl(t)?Ya(t):e===null||e.memoizedState.isDehydrated&&(t.flags&256)===0||(t.flags|=1024,Wu())),he(t),null;case 26:var l=t.type,i=t.memoizedState;return e===null?(Ya(t),i!==null?(he(t),Bg(t,i)):(he(t),af(t,l,null,o,a))):i?i!==e.memoizedState?(Ya(t),he(t),Bg(t,i)):(he(t),t.flags&=-16777217):(e=e.memoizedProps,e!==o&&Ya(t),he(t),af(t,l,e,o,a)),null;case 27:if(Mn(t),a=go.current,l=t.type,e!==null&&t.stateNode!=null)e.memoizedProps!==o&&Ya(t);else{if(!o){if(t.stateNode===null)throw Error(A(166));return he(t),t.subtreeFlags&=-33554433,null}e=Oa.current,Cl(t)?$0(t,e):(e=P1(l,o,a),t.stateNode=e,Ya(t))}return he(t),t.subtreeFlags&=-33554433,null;case 5:if(Mn(t),l=t.type,e!==null&&t.stateNode!=null)e.memoizedProps!==o&&Ya(t);else{if(!o){if(t.stateNode===null)throw Error(A(166));return he(t),t.subtreeFlags&=-33554433,null}if(i=Oa.current,Cl(t))$0(t,i);else{var r=pr(go.current);switch(i){case 1:i=r.createElementNS("http://www.w3.org/2000/svg",l);break;case 2:i=r.createElementNS("http://www.w3.org/1998/Math/MathML",l);break;default:switch(l){case"svg":i=r.createElementNS("http://www.w3.org/2000/svg",l);break;case"math":i=r.createElementNS("http://www.w3.org/1998/Math/MathML",l);break;case"script":i=r.createElement("div"),i.innerHTML="<script><\/script>",i=i.removeChild(i.firstChild);break;case"select":i=typeof o.is=="string"?r.createElement("select",{is:o.is}):r.createElement("select"),o.multiple?i.multiple=!0:o.size&&(i.size=o.size);break;default:i=typeof o.is=="string"?r.createElement(l,{is:o.is}):r.createElement(l)}}i[gt]=t,i[kt]=o;e:for(r=t.child;r!==null;){if(r.tag===5||r.tag===6)i.appendChild(r.stateNode);else if(r.tag!==4&&r.tag!==27&&r.child!==null){r.child.return=r,r=r.child;continue}if(r===t)break e;for(;r.sibling===null;){if(r.return===null||r.return===t)break e;r=r.return}r.sibling.return=r.return,r=r.sibling}t.stateNode=i;e:switch(xt(i,l,o),l){case"button":case"input":case"select":case"textarea":o=!!o.autoFocus;break e;case"img":o=!0;break e;default:o=!1}o&&Ya(t)}}return he(t),t.subtreeFlags&=-33554433,af(t,t.type,e===null?null:e.memoizedProps,t.pendingProps,a),null;case 6:if(e&&t.stateNode!=null)e.memoizedProps!==o&&Ya(t);else{if(typeof o!="string"&&t.stateNode===null)throw Error(A(166));if(e=go.current,Cl(t)){if(e=t.stateNode,a=t.memoizedProps,o=null,l=ft,l!==null)switch(l.tag){case 27:case 5:o=l.memoizedProps}e[gt]=t,e=!!(e.nodeValue===a||o!==null&&o.suppressHydrationWarning===!0||G1(e.nodeValue,a)),e||Bo(t,!0)}else e=pr(e).createTextNode(o),e[gt]=t,t.stateNode=e}return he(t),null;case 31:if(a=t.memoizedState,e===null||e.memoizedState!==null){if(o=Cl(t),a!==null){if(e===null){if(!o)throw Error(A(318));if(e=t.memoizedState,e=e!==null?e.dehydrated:null,!e)throw Error(A(557));e[gt]=t}else jo(),(t.flags&128)===0&&(t.memoizedState=null),t.flags|=4;he(t),e=!1}else a=Wu(),e!==null&&e.memoizedState!==null&&(e.memoizedState.hydrationErrors=a),e=!0;if(!e)return t.flags&256?(Xt(t),t):(Xt(t),null);if((t.flags&128)!==0)throw Error(A(558))}return he(t),null;case 13:if(o=t.memoizedState,e===null||e.memoizedState!==null&&e.memoizedState.dehydrated!==null){if(l=Cl(t),o!==null&&o.dehydrated!==null){if(e===null){if(!l)throw Error(A(318));if(l=t.memoizedState,l=l!==null?l.dehydrated:null,!l)throw Error(A(317));l[gt]=t}else jo(),(t.flags&128)===0&&(t.memoizedState=null),t.flags|=4;he(t),l=!1}else l=Wu(),e!==null&&e.memoizedState!==null&&(e.memoizedState.hydrationErrors=l),l=!0;if(!l)return t.flags&256?(Xt(t),t):(Xt(t),null)}return Xt(t),(t.flags&128)!==0?(t.lanes=a,t):(a=o!==null,e=e!==null&&e.memoizedState!==null,a&&(o=t.child,l=null,o.alternate!==null&&o.alternate.memoizedState!==null&&o.alternate.memoizedState.cachePool!==null&&(l=o.alternate.memoizedState.cachePool.pool),i=null,o.memoizedState!==null&&o.memoizedState.cachePool!==null&&(i=o.memoizedState.cachePool.pool),i!==l&&(o.flags|=2048)),a!==e&&a&&(t.child.flags|=8192),an(t,t.updateQueue),he(t),null);case 4:return Wl(),e===null&&hm(t.stateNode.containerInfo),t.flags|=67108864,he(t),null;case 10:return ka(t.type),he(t),null;case 19:if(Ic(t),o=t.memoizedState,o===null)return he(t),null;if(l=(t.flags&128)!==0,i=o.rendering,i===null)if(l)Vi(o,!1);else{if(Re!==0||e!==null&&(e.flags&128)!==0)for(e=t.child;e!==null;){if(i=Qn(e),i!==null){for(t.flags|=128,Vi(o,!1),e=i.updateQueue,t.updateQueue=e,an(t,e),t.subtreeFlags=0,e=a,a=t.child;a!==null;)$h(a,e),a=a.sibling;return fr(t,_t.current&1|2),Q&&Ga(t,o.treeForkCount),t.child}e=e.sibling}o.tail!==null&&jt()>Jn&&(t.flags|=128,l=!0,Vi(o,!1),t.lanes=4194304)}else{if(!l)if(e=Qn(i),e!==null){if(t.flags|=128,l=!0,e=e.updateQueue,t.updateQueue=e,an(t,e),Vi(o,!0),o.tail===null&&o.tailMode!=="collapsed"&&o.tailMode!=="visible"&&!i.alternate&&!Q)return he(t),null}else 2*jt()-o.renderingStartTime>Jn&&a!==536870912&&(t.flags|=128,l=!0,Vi(o,!1),t.lanes=4194304);o.isBackwards?(i.sibling=t.child,t.child=i):(e=o.last,e!==null?e.sibling=i:t.child=i,o.last=i)}if(o.tail!==null){e=o.tail;e:{for(a=e;a!==null;){if(a.alternate!==null){a=!1;break e}a=a.sibling}a=!0}return o.rendering=e,o.tail=e.sibling,o.renderingStartTime=jt(),e.sibling=null,i=_t.current,i=l?i&1|2:i&1,o.tailMode==="visible"||o.tailMode==="collapsed"||!a||Q?fr(t,i):(a=i,_e(yt,t),_e(_t,a),Bt===null&&(Bt=t)),Q&&Ga(t,o.treeForkCount),e}return he(t),null;case 22:case 23:return Xt(t),Lc(),o=t.memoizedState!==null,e!==null?e.memoizedState!==null!==o&&(t.flags|=8192):o&&(t.flags|=8192),o?(a&536870912)!==0&&(t.flags&128)===0&&(he(t),t.subtreeFlags&6&&(t.flags|=8192)):he(t),a=t.updateQueue,a!==null&&an(t,a.retryQueue),a=null,e!==null&&e.memoizedState!==null&&e.memoizedState.cachePool!==null&&(a=e.memoizedState.cachePool.pool),o=null,t.memoizedState!==null&&t.memoizedState.cachePool!==null&&(o=t.memoizedState.cachePool.pool),o!==a&&(t.flags|=2048),e!==null&&vt(Xo),null;case 24:return a=null,e!==null&&(a=e.memoizedState.cache),t.memoizedState.cache!==a&&(t.flags|=2048),ka(je),he(t),null;case 25:return null;case 30:return t.flags|=33554432,he(t),null}throw Error(A(156,t.tag))}function RS(e,t){switch(Fc(t),t.tag){case 1:return e=t.flags,e&65536?(t.flags=e&-65537|128,t):null;case 3:return ka(je),Wl(),e=t.flags,(e&65536)!==0&&(e&128)===0?(t.flags=e&-65537|128,t):null;case 26:case 27:case 5:return Mn(t),null;case 31:if(t.memoizedState!==null){if(Xt(t),t.alternate===null)throw Error(A(340));jo()}return e=t.flags,e&65536?(t.flags=e&-65537|128,t):null;case 13:if(Xt(t),e=t.memoizedState,e!==null&&e.dehydrated!==null){if(t.alternate===null)throw Error(A(340));jo()}return e=t.flags,e&65536?(t.flags=e&-65537|128,t):null;case 19:return Ic(t),e=t.flags,e&65536?(t.flags=e&-65537|128,e=t.memoizedState,e!==null&&(e.rendering=null,e.tail=null),t.flags|=4,t):null;case 4:return Wl(),null;case 10:return ka(t.type),null;case 22:case 23:return Xt(t),Lc(),e!==null&&vt(Xo),e=t.flags,e&65536?(t.flags=e&-65537|128,t):null;case 24:return ka(je),null;case 25:return null;default:return null}}function Jv(e,t){switch(Fc(t),t.tag){case 3:ka(je),Wl();break;case 26:case 27:case 5:Mn(t);break;case 4:Wl();break;case 31:t.memoizedState!==null&&Xt(t);break;case 13:Xt(t);break;case 19:Ic(t);break;case 10:ka(t.type);break;case 22:case 23:Xt(t),Lc(),e!==null&&vt(Xo);break;case 24:ka(je)}}function zr(e,t){try{var a=t.updateQueue,o=a!==null?a.lastEffect:null;if(o!==null){var l=o.next;a=l;do{if((a.tag&e)===e){o=void 0;var i=a.create,r=a.inst;o=i(),r.destroy=o}a=a.next}while(a!==l)}}catch(n){se(t,t.return,n)}}function Oo(e,t,a){try{var o=t.updateQueue,l=o!==null?o.lastEffect:null;if(l!==null){var i=l.next;o=i;do{if((o.tag&e)===e){var r=o.inst,n=r.destroy;if(n!==void 0){r.destroy=void 0,l=t;var s=a,u=n;try{u()}catch(d){se(l,s,d)}}}o=o.next}while(o!==i)}}catch(d){se(t,t.return,d)}}function $v(e){var t=e.updateQueue;if(t!==null){var a=e.stateNode;try{uv(t,a)}catch(o){se(e,e.return,o)}}}function e1(e,t,a){a.props=$o(e.type,e.memoizedProps),a.state=e.memoizedState;try{a.componentWillUnmount()}catch(o){se(e,t,o)}}function ba(e,t){try{var a=e.ref;if(a!==null){switch(e.tag){case 26:case 27:case 5:var o=e.stateNode;break;case 30:var l=e.stateNode,i=qa(e.memoizedProps,l);(l.ref===null||l.ref.name!==i)&&(l.ref=X1(i)),o=l.ref;break;case 7:if(e.stateNode===null){var r=new Jt(e);Ft(e.child,!1,bb,r,void 0,void 0),e.stateNode=r}o=e.stateNode;break;default:o=e.stateNode}typeof a=="function"?e.refCleanup=a(o):a.current=o}}catch(n){se(e,t,n)}}function pt(e,t){var a=e.ref,o=e.refCleanup;if(a!==null)if(typeof o=="function")try{o()}catch(l){se(e,t,l)}finally{e.refCleanup=null,e=e.alternate,e!=null&&(e.refCleanup=null)}else if(typeof a=="function")try{a(null)}catch(l){se(e,t,l)}else a.current=null}function jn(e,t){if((e.tag===5||e.tag===27||e.tag===6)&&e.alternate===null&&t!==null)for(var a=0;a<t.length;a++)K1(e.stateNode,t[a])}function zg(e){for(var t=e.return;t!==null&&(um(t)&&K1(e.stateNode,t.stateNode),!sm(t));)t=t.return}function $i(e){for(var t=e.return;t!==null&&(um(t)&&Ab(e.stateNode,t.stateNode),!sm(t));)t=t.return}function sm(e){return e.tag===5||e.tag===3||e.tag===27}function um(e){return e&&e.tag===7&&e.stateNode!==null}function Jf(e){var t=e.type,a=e.memoizedProps,o=e.stateNode;try{e:switch(t){case"button":case"input":case"select":case"textarea":a.autoFocus&&o.focus();break e;case"img":a.src?o.src=a.src:a.srcSet&&(o.srcset=a.srcSet)}}catch(l){se(e,e.return,l)}}function of(e,t,a){try{var o=e.stateNode;lb(o,e.type,a,t),o[kt]=t}catch(l){se(e,e.return,l)}}function t1(e){return e.tag===5||e.tag===3||e.tag===26||e.tag===27&&To(e.type)||e.tag===4}function lf(e){e:for(;;){for(;e.sibling===null;){if(e.return===null||t1(e.return))return null;e=e.return}for(e.sibling.return=e.return,e=e.sibling;e.tag!==5&&e.tag!==6&&e.tag!==18;){if(e.tag===27&&To(e.type)||e.flags&2||e.child===null||e.tag===4)continue e;e.child.return=e,e=e.child}if(!(e.flags&2))return e.stateNode}}function $f(e,t,a,o){var l=e.tag;if(l===5||l===6)l=e.stateNode,t?(a.nodeType===9?a.body:a.nodeName==="HTML"?a.ownerDocument.body:a).insertBefore(l,t):(t=a.nodeType===9?a.body:a.nodeName==="HTML"?a.ownerDocument.body:a,t.appendChild(l),a=a._reactRootContainer,a!=null||t.onclick!==null||(t.onclick=wa)),jn(e,o),ee=!0;else if(l!==4&&(l===27&&(jn(e,o),o=null,To(e.type)&&(a=e.stateNode,t=null)),e=e.child,e!==null))for($f(e,t,a,o),e=e.sibling;e!==null;)$f(e,t,a,o),e=e.sibling}function Kn(e,t,a,o){var l=e.tag;if(l===5||l===6)l=e.stateNode,t?a.insertBefore(l,t):a.appendChild(l),jn(e,o),ee=!0;else if(l!==4&&(l===27&&(jn(e,o),o=null,To(e.type)&&(a=e.stateNode)),e=e.child,e!==null))for(Kn(e,t,a,o),e=e.sibling;e!==null;)Kn(e,t,a,o),e=e.sibling}function a1(e){var t=e.stateNode,a=e.memoizedProps;try{for(var o=e.type,l=t.attributes;l.length;)t.removeAttributeNode(l[0]);xt(t,o,a),t[gt]=e,t[kt]=a}catch(i){se(e,e.return,i)}}var Zn=!1,Lt=null;function Og(e){(e.tag===30||(e.subtreeFlags&33554432)!==0)&&(Zn=!0)}var Aa=null;function Eg(){var e=Aa;return Aa=null,e}var Yt=0;function di(e,t,a,o,l){return Yt=0,o1(e.child,t,a,o,l)}function o1(e,t,a,o,l){for(var i=!1;e!==null;){if(e.tag===5){var r=e.stateNode;if(o!==null){var n=xc(r);o.push(n),n.view&&(i=!0)}else i||xc(r).view&&(i=!0);Zn=!0,k1(r,Yt===0?t:t+"_"+Yt,a),Yt++}else(e.tag!==22||e.memoizedState===null)&&(e.tag===30&&l||o1(e.child,t,a,o,l)&&(i=!0));e=e.sibling}return i}function Ua(e,t){for(;e!==null;)e.tag===5?Q1(e.stateNode,e.memoizedProps):(e.tag!==22||e.memoizedState===null)&&(e.tag===30&&t||Ua(e.child,t)),e=e.sibling}function Sn(e){if((e.subtreeFlags&18874368)!==0)for(e=e.child;e!==null;){if((e.tag!==22||e.memoizedState===null)&&(Sn(e),e.tag===30&&(e.flags&18874368)!==0&&e.stateNode.paired)){var t=e.memoizedProps;if(t.name==null||t.name==="auto")throw Error(A(544));var a=t.name;t=Za(t.default,t.share),t!=="none"&&(di(e,a,t,null,!1)||Ua(e.child,!1))}e=e.sibling}}function ec(e,t){if(e.tag===30){var a=e.stateNode,o=e.memoizedProps,l=qa(o,a),i=Za(o.default,a.paired?o.share:o.enter);i!=="none"?di(e,l,i,null,!1)?(Sn(e),a.paired||t||ai(e,o.onEnter)):Ua(e.child,!1):Sn(e)}else if((e.subtreeFlags&33554432)!==0)for(e=e.child;e!==null;)ec(e,t),e=e.sibling;else Sn(e)}function tc(e){if(Lt!==null&&Lt.size!==0){var t=Lt;if((e.subtreeFlags&18874368)!==0)for(e=e.child;e!==null;){if(e.tag!==22||e.memoizedState===null){if(e.tag===30&&(e.flags&18874368)!==0){var a=e.memoizedProps,o=a.name;if(o!=null&&o!=="auto"){var l=t.get(o);if(l!==void 0){var i=Za(a.default,a.share);if(i!=="none"&&(di(e,o,i,null,!1)?(i=e.stateNode,l.paired=i,i.paired=l,ai(e,a.onShare)):Ua(e.child,!1)),t.delete(o),t.size===0)break}}}tc(e)}e=e.sibling}}}function ac(e){if(e.tag===30){var t=e.memoizedProps,a=qa(t,e.stateNode),o=Lt!==null?Lt.get(a):void 0,l=Za(t.default,o!==void 0?t.share:t.exit);l!=="none"&&(di(e,a,l,null,!1)?o!==void 0?(l=e.stateNode,o.paired=l,l.paired=o,Lt.delete(a),ai(e,t.onShare)):ai(e,t.onExit):Ua(e.child,!1)),Lt!==null&&tc(e)}else if((e.subtreeFlags&33554432)!==0)for(e=e.child;e!==null;)ac(e),e=e.sibling;else Lt!==null&&tc(e)}function l1(e){for(e=e.child;e!==null;){if(e.tag===30){var t=e.memoizedProps,a=qa(t,e.stateNode);t=Za(t.default,t.update),e.flags&=-5,t!=="none"&&di(e,a,t,e.memoizedState=[],!1)}else(e.subtreeFlags&33554432)!==0&&l1(e);e=e.sibling}}function oc(e){if((e.subtreeFlags&18874368)!==0)for(e=e.child;e!==null;){if(e.tag!==22||e.memoizedState===null){if(e.tag===30&&(e.flags&18874368)!==0){var t=e.stateNode;t.paired!==null&&(t.paired=null,Ua(e.child,!1))}oc(e)}e=e.sibling}}function bn(e){if(e.tag===30)e.stateNode.paired=null,Ua(e.child,!1),oc(e);else if((e.subtreeFlags&33554432)!==0)for(e=e.child;e!==null;)bn(e),e=e.sibling;else oc(e)}function i1(e){for(e=e.child;e!==null;)e.tag===30?Ua(e.child,!1):(e.subtreeFlags&33554432)!==0&&i1(e),e=e.sibling}function fm(e,t,a,o,l,i,r){for(var n=!1;t!==null;){if(t.tag===5){var s=t.stateNode;if(i!==null&&Yt<i.length){var u=i[Yt],d=xc(s);(u.view||d.view)&&(n=!0);var p;if(p=(e.flags&4)===0)if(d.clip)p=!0;else{p=u.rect;var c=d.rect;p=p.y!==c.y||p.x!==c.x||p.height!==c.height||p.width!==c.width}p&&(e.flags|=4),d.abs?d=!u.abs:(u=u.rect,d=d.rect,d=u.height!==d.height||u.width!==d.width),d&&(e.flags|=32)}else e.flags|=32;(e.flags&4)!==0&&k1(s,Yt===0?a:a+"_"+Yt,l),n&&(e.flags&4)!==0||(Aa===null&&(Aa=[]),Aa.push(s,Yt===0?o:o+"_"+Yt,t.memoizedProps)),Yt++}else(t.tag!==22||t.memoizedState===null)&&(t.tag===30&&r?e.flags|=t.flags&32:fm(e,t.child,a,o,l,i,r)&&(n=!0));t=t.sibling}return n}function r1(e,t){for(e=e.child;e!==null;){if(e.tag===30){var a=e.memoizedProps,o=e.stateNode,l=qa(a,o),i=Za(a.default,a.update);if(t){o=o.clones;var r=o===null?null:o.map(fb)}else r=e.memoizedState,e.memoizedState=null;o=e;var n=e.child;Yt=0,l=fm(o,n,l,l,i,r,!1),(e.flags&4)!==0&&l&&(t||ai(e,a.onUpdate))}else(e.subtreeFlags&33554432)!==0&&r1(e,t);e=e.sibling}}var nt=!1,le=!1,xa=!1,rf=!1,Ug=typeof WeakSet=="function"?WeakSet:Set,st=null,ya=!1,qi=!1,Pn=!1,lc=!1;function VS(e,t,a){if(e=e.containerInfo,hc=si,e=Lh(e),Nc(e)){if("selectionStart"in e)var o={start:e.selectionStart,end:e.selectionEnd};else e:{o=(o=e.ownerDocument)&&o.defaultView||window;var l=o.getSelection&&o.getSelection();if(l&&l.rangeCount!==0){o=l.anchorNode;var i=l.anchorOffset,r=l.focusNode;l=l.focusOffset;try{o.nodeType,r.nodeType}catch{o=null;break e}var n=0,s=-1,u=-1,d=0,p=0,c=e,h=null;t:for(;;){for(var y;c!==o||i!==0&&c.nodeType!==3||(s=n+i),c!==r||l!==0&&c.nodeType!==3||(u=n+l),c.nodeType===3&&(n+=c.nodeValue.length),(y=c.firstChild)!==null;)h=c,c=y;for(;;){if(c===e)break t;if(h===o&&++d===i&&(s=n),h===r&&++p===l&&(u=n),(y=c.nextSibling)!==null)break;c=h,h=c.parentNode}c=y}o=s===-1||u===-1?null:{start:s,end:u}}else o=null}o=o||{start:0,end:0}}else o=null;for(vc={focusedElem:e,selectionRange:o},si=!1,a=(a&335544064)===a,st=t,t=a?9270:1024;st!==null;){if(e=st,a&&(o=e.deletions,o!==null))for(i=0;i<o.length;i++)a&&ac(o[i]);if(e.alternate===null&&(e.flags&2)!==0)a&&Og(e),on(a);else{if(e.tag===22){if(o=e.alternate,e.memoizedState!==null){o!==null&&o.memoizedState===null&&a&&ac(o),on(a);continue}else if(o!==null&&o.memoizedState!==null){a&&Og(e),on(a);continue}}o=e.child,(e.subtreeFlags&t)!==0&&o!==null?(o.return=e,st=o):(a&&l1(e),on(a))}}Lt=null}function on(e){for(;st!==null;){var t=st,a=e,o=t.alternate,l=t.flags;switch(t.tag){case 0:case 11:case 15:break;case 1:if((l&1024)!==0&&o!==null){a=void 0,l=o.memoizedProps,o=o.memoizedState;var i=t.stateNode;try{var r=$o(t.type,l);a=i.getSnapshotBeforeUpdate(r,o),i.__reactInternalSnapshotBeforeUpdate=a}catch(n){se(t,t.return,n)}}break;case 3:if((l&1024)!==0){if(o=t.stateNode.containerInfo,a=o.nodeType,a===9)yc(o);else if(a===1)switch(o.nodeName){case"HEAD":case"HTML":case"BODY":yc(o);break;default:o.textContent=""}}break;case 5:case 26:case 27:case 6:case 4:case 17:break;case 30:a&&o!==null&&(a=qa(o.memoizedProps,o.stateNode),l=t.memoizedProps,l=Za(l.default,l.update),l!=="none"&&di(o,a,l,o.memoizedState=[],!0));break;default:if((l&1024)!==0)throw Error(A(163))}if(o=t.sibling,o!==null){o.return=t.return,st=o;break}st=t.return}}function n1(e,t,a){var o=a.flags;switch(a.tag){case 0:case 11:case 15:Sa(e,a),o&4&&zr(5,a);break;case 1:if(Sa(e,a),o&4)if(e=a.stateNode,t===null)try{e.componentDidMount()}catch(r){se(a,a.return,r)}else{var l=$o(a.type,t.memoizedProps);t=t.memoizedState;try{e.componentDidUpdate(l,t,e.__reactInternalSnapshotBeforeUpdate)}catch(r){se(a,a.return,r)}}o&64&&$v(a),o&512&&ba(a,a.return);break;case 3:if(Sa(e,a),o&64&&(e=a.updateQueue,e!==null)){if(t=null,a.child!==null)switch(a.child.tag){case 27:case 5:t=a.child.stateNode;break;case 1:t=a.child.stateNode}try{uv(e,t)}catch(r){se(a,a.return,r)}}break;case 27:t===null&&o&4&&a1(a);case 26:case 5:Sa(e,a),t===null&&o&4&&Jf(a),o&512&&ba(a,a.return);break;case 12:Sa(e,a);break;case 31:Sa(e,a),o&4&&c1(e,a);break;case 13:Sa(e,a),o&4&&m1(e,a),o&64&&(e=a.memoizedState,e!==null&&(e=e.dehydrated,e!==null&&(a=jS.bind(null,a),Bb(e,a))));break;case 22:if(o=a.memoizedState!==null||nt,!o){var i=t!==null&&t.memoizedState!==null||le;t=nt,l=le,nt=o,(le=i)&&!l?(o=2,(a.subtreeFlags&8772)!==0&&(o|=1),ca(e,a,o)):Sa(e,a),nt=t,le=l}break;case 30:Sa(e,a),o&512&&ba(a,a.return);break;case 7:o&512&&ba(a,a.return);default:Sa(e,a)}}function ic(e,t){for(e=e.child;e!==null;)s1(e,t),e=e.sibling}function s1(e,t){switch(e.tag){case 5:case 26:try{var a=e.stateNode;if(t){var o=a.style;typeof o.setProperty=="function"?o.setProperty("display","none","important"):o.display="none"}else{var l=e.stateNode,i=e.memoizedProps.style,r=i!=null&&i.hasOwnProperty("display")?i.display:null;l.style.display=r==null||typeof r=="boolean"?"":(""+r).trim()}}catch(s){se(e,e.return,s)}rc(e,t);break;case 6:try{e.stateNode.nodeValue=t?"":e.memoizedProps,ee=!0}catch(s){se(e,e.return,s)}break;case 18:try{var n=e.stateNode;t?Ig(n,!0):Ig(e.stateNode,!1)}catch(s){se(e,e.return,s)}break;case 22:case 23:e.memoizedState===null&&ic(e,t);break;default:ic(e,t)}}function rc(e,t){if(e.subtreeFlags&67108864)for(e=e.child;e!==null;){e:{var a=e,o=t;switch(a.tag){case 4:s1(a,o);break e;case 22:a.memoizedState===null&&rc(a,o);break e;default:rc(a,o)}}e=e.sibling}}function u1(e){var t=e.alternate;t!==null&&(e.alternate=null,u1(t)),e.child=null,e.deletions=null,e.sibling=null,e.tag===5&&(t=e.stateNode,t!==null&&rs(t)),e.stateNode=null,e.return=null,e.dependencies=null,e.memoizedProps=null,e.memoizedState=null,e.pendingProps=null,e.stateNode=null,e.updateQueue=null}var we=null,Vt=!1;function fa(e,t,a){for(a=a.child;a!==null;)f1(e,t,a),a=a.sibling}function f1(e,t,a){if(Kt&&typeof Kt.onCommitFiberUnmount=="function")try{Kt.onCommitFiberUnmount(yr,a)}catch{}switch(a.tag){case 26:le||pt(a,t),fa(e,t,a),a.memoizedState?a.memoizedState.count--:a.stateNode&&!le&&(a=a.stateNode,a.parentNode.removeChild(a));break;case 27:le||pt(a,t),$i(a);var o=we,l=Vt;To(a.type)&&(we=a.stateNode,Vt=!1),fa(e,t,a),W1(a.stateNode,a.type,a.memoizedProps),we=o,Vt=l;break;case 5:le||pt(a,t),$i(a);case 6:if(a.tag===6&&$i(a),o=we,l=Vt,we=null,fa(e,t,a),we=o,Vt=l,we!==null)if(Vt)try{(we.nodeType===9?we.body:we.nodeName==="HTML"?we.ownerDocument.body:we).removeChild(a.stateNode),ee=!0}catch(i){se(a,t,i)}else try{we.removeChild(a.stateNode),ee=!0}catch(i){se(a,t,i)}break;case 18:we!==null&&(Vt?(e=we,Lg(e.nodeType===9?e.body:e.nodeName==="HTML"?e.ownerDocument.body:e,a.stateNode),ui(e)):Lg(we,a.stateNode));break;case 4:o=we,l=Vt,we=a.stateNode.containerInfo,Vt=!0,fa(e,t,a),we=o,Vt=l;break;case 0:case 11:case 14:case 15:Oo(2,a,t),le||Oo(4,a,t),fa(e,t,a);break;case 1:le||(pt(a,t),o=a.stateNode,typeof o.componentWillUnmount=="function"&&e1(a,t,o)),fa(e,t,a);break;case 21:fa(e,t,a);break;case 22:le=(o=le)||a.memoizedState!==null,fa(e,t,a),le=o;break;case 30:pt(a,t),fa(e,t,a);break;case 7:le||pt(a,t),fa(e,t,a);break;default:fa(e,t,a)}}function c1(e,t){if(t.memoizedState===null&&(e=t.alternate,e!==null&&(e=e.memoizedState,e!==null))){e=e.dehydrated;try{ui(e)}catch(a){se(t,t.return,a)}}}function m1(e,t){if(t.memoizedState===null&&(e=t.alternate,e!==null&&(e=e.memoizedState,e!==null&&(e=e.dehydrated,e!==null))))try{ui(e)}catch(a){se(t,t.return,a)}}function NS(e){switch(e.tag){case 31:case 13:case 19:var t=e.stateNode;return t===null&&(t=e.stateNode=new Ug),t;case 22:return e=e.stateNode,t=e._retryCache,t===null&&(t=e._retryCache=new Ug),t;default:throw Error(A(435,e.tag))}}function ln(e,t){var a=NS(e);t.forEach(function(o){if(!a.has(o)){a.add(o);var l=KS.bind(null,e,o);o.then(l,l)}})}function Tt(e,t,a){var o=t.deletions;if(o!==null)for(var l=0;l<o.length;l++){var i=o[l],r=e,n=t,s=n;e:for(;s!==null;){switch(s.tag){case 27:if(To(s.type)){we=s.stateNode,Vt=!1;break e}break;case 5:we=s.stateNode,Vt=!1;break e;case 3:case 4:we=s.stateNode.containerInfo,Vt=!0;break e}s=s.return}if(we===null)throw Error(A(160));f1(r,n,i),we=null,Vt=!1,r=i.alternate,r!==null&&(r.return=null),i.return=null}if(t.subtreeFlags&13886)for(t=t.child;t!==null;)d1(t,e,a),t=t.sibling}var ma=null;function d1(e,t,a){var o=e.alternate,l=e.flags;switch(e.tag){case 0:case 11:case 14:case 15:if(l&4&&(o=e.updateQueue,o=o!==null?o.events:null,o!==null))for(var i=0;i<o.length;i++){var r=o[i];r.ref.impl=r.nextImpl}Tt(t,e,a),Mt(e),l&4&&(Oo(3,e,e.return),zr(3,e),Oo(5,e,e.return));break;case 1:Tt(t,e,a),Mt(e),l&512&&(le||o===null||pt(o,o.return)),l&64&&nt&&(e=e.updateQueue,e!==null&&(t=e.callbacks,t!==null&&(a=e.shared.hiddenCallbacks,e.shared.hiddenCallbacks=a===null?t:a.concat(t))));break;case 26:if(i=ma,Tt(t,e,a),Mt(e),l&512&&(le||o===null||pt(o,o.return)),l&4)if(l=o!==null?o.memoizedState:null,a=e.memoizedState,o===null)if(a===null)if(e.stateNode===null)if(nt)e.stateNode=F1(e.type,e.memoizedProps,t.containerInfo,e);else{e:{t=e.type,a=e.memoizedProps,l=i.ownerDocument||i;t:switch(t){case"title":o=l.getElementsByTagName("title")[0],(!o||o[Ar]||o[gt]||o.namespaceURI==="http://www.w3.org/2000/svg"||o.hasAttribute("itemprop"))&&(o=l.createElement(t),l.head.insertBefore(o,l.querySelector("head > title"))),xt(o,t,a),o[gt]=e,ut(o),t=o;break e;case"link":if(i=eh("link","href",l).get(t+(a.href||""))){for(r=0;r<i.length;r++)if(o=i[r],o.getAttribute("href")===(a.href==null||a.href===""?null:a.href)&&o.getAttribute("rel")===(a.rel==null?null:a.rel)&&o.getAttribute("title")===(a.title==null?null:a.title)&&o.getAttribute("crossorigin")===(a.crossOrigin==null?null:a.crossOrigin)){i.splice(r,1);break t}}o=l.createElement(t),xt(o,t,a),l.head.appendChild(o);break;case"meta":if(i=eh("meta","content",l).get(t+(a.content||""))){for(r=0;r<i.length;r++)if(o=i[r],o.getAttribute("content")===(a.content==null?null:""+a.content)&&o.getAttribute("name")===(a.name==null?null:a.name)&&o.getAttribute("property")===(a.property==null?null:a.property)&&o.getAttribute("http-equiv")===(a.httpEquiv==null?null:a.httpEquiv)&&o.getAttribute("charset")===(a.charSet==null?null:a.charSet)){i.splice(r,1);break t}}o=l.createElement(t),xt(o,t,a),l.head.appendChild(o);break;default:throw Error(A(468,t))}o[gt]=e,ut(o),t=o}e.stateNode=t}else nt||Ac(i,e.type,e.stateNode);else e.stateNode=$g(i,a,e.memoizedProps);else l!==a?(l===null?(t=o.stateNode,t===null||le||t.parentNode.removeChild(t)):l.count--,a===null?nt||Ac(i,e.type,e.stateNode):$g(i,a,e.memoizedProps)):a===null&&e.stateNode!==null&&of(e,e.memoizedProps,o.memoizedProps);break;case 27:Tt(t,e,a),Mt(e),l&512&&(le||o===null||pt(o,o.return)),o!==null&&l&4&&of(e,e.memoizedProps,o.memoizedProps);break;case 5:if(i=xa,xa=!1,Tt(t,e,a),xa=i,Mt(e),l&512&&(le||o===null||pt(o,o.return)),e.flags&32){t=e.stateNode;try{$l(t,""),ee=!0}catch(d){se(e,e.return,d)}}l&4&&e.stateNode!=null&&(t=e.memoizedProps,of(e,t,o!==null?o.memoizedProps:t)),l&1024&&(rf=!0);break;case 6:if(Tt(t,e,a),Mt(e),l&4){if(e.stateNode===null)throw Error(A(162));t=e.memoizedProps,a=e.stateNode;try{a.nodeValue=t,ee=!0}catch(d){se(e,e.return,d)}}break;case 3:if(ee=!1,Bn=null,i=ma,ma=gr(t.containerInfo),Tt(t,e,a),ma=i,Mt(e),l&4&&o!==null&&o.memoizedState.isDehydrated)try{ui(t.containerInfo)}catch(d){se(e,e.return,d)}rf&&(rf=!1,p1(e)),ee=!1;break;case 4:l=xa,xa=nt,o=N0(),i=ma,ma=gr(e.stateNode.containerInfo),Tt(t,e,a),Mt(e),ma=i,ee&&qi&&(Pn=!0),ee=o,xa=l;break;case 12:Tt(t,e,a),Mt(e);break;case 31:Tt(t,e,a),Mt(e),l&4&&(t=e.updateQueue,t!==null&&(e.updateQueue=null,ln(e,t)));break;case 13:Tt(t,e,a),Mt(e),e.child.flags&8192&&e.memoizedState!==null!=(o!==null&&o.memoizedState!==null)&&(xs=jt()),l&4&&(t=e.updateQueue,t!==null&&(e.updateQueue=null,ln(e,t)));break;case 22:i=e.memoizedState!==null,r=o!==null&&o.memoizedState!==null;var n=nt,s=le,u=xa;nt=n||i,xa=u||i,le=s||r,Tt(t,e,a),le=s,xa=u,nt=n,Mt(e),l&8192&&(t=e.stateNode,t._visibility=i?t._visibility&-2:t._visibility|1,!i||o===null||r||nt||le||(t=r||le,a=nt,o=le,nt=i||nt,le=t,lo(e,2),nt=a,le=o),!i&&xa||ic(e,i)),l&4&&(t=e.updateQueue,t!==null&&(a=t.retryQueue,a!==null&&(t.retryQueue=null,ln(e,a))));break;case 19:Tt(t,e,a),Mt(e),l&4&&(t=e.updateQueue,t!==null&&(e.updateQueue=null,ln(e,t)));break;case 30:l&512&&(le||o===null||pt(o,o.return)),l=N0(),i=qi,r=(a&335544064)===a,n=e.memoizedProps,qi=r&&Za(n.default,n.update)!=="none",Tt(t,e,a),Mt(e),r&&o!==null&&ee&&(e.flags|=4),qi=i,ee=l;break;case 21:break;case 7:l&512&&(le||o===null||pt(o,o.return)),o&&o.stateNode!==null&&(o.stateNode._fragmentFiber=e);default:Tt(t,e,a),Mt(e)}}function Mt(e){var t=e.flags;if(t&2){try{for(var a,o=e.return;o!==null;){if(t1(o)){a=o;break}o=o.return}o=null;for(var l=e.return;l!==null;){if(um(l)){var i=l.stateNode;o===null?o=[i]:o.push(i)}if(sm(l))break;l=l.return}var r=o;if(a==null)throw Error(A(160));switch(a.tag){case 27:var n=a.stateNode,s=lf(e);Kn(e,s,n,r);break;case 5:var u=a.stateNode;a.flags&32&&($l(u,""),a.flags&=-33);var d=lf(e);Kn(e,d,u,r);break;case 3:case 4:var p=a.stateNode.containerInfo,c=lf(e);$f(e,c,p,r);break;default:throw Error(A(161))}}catch(h){se(e,e.return,h)}e.flags&=-3}t&4096&&(e.flags&=-4097)}function p1(e){if(e.subtreeFlags&1024)for(e=e.child;e!==null;){var t=e;p1(t),t.tag===5&&t.flags&1024&&(t=t.stateNode,si=!0,t.reset(),si=!1),e=e.sibling}}function wl(e,t){if(t.subtreeFlags&9270)for(t=t.child;t!==null;)g1(t,e),t=t.sibling;else r1(t,!1)}function g1(e,t){var a=e.alternate;if(a===null)ec(e,!1);else switch(e.tag){case 3:if(lc=ya=!1,Eg(),wl(t,e),!ya&&!Pn){if(e=Aa,e!==null)for(var o=0;o<e.length;o+=3){a=e[o];var l=e[o+1];Q1(a,e[o+2]),a=a.ownerDocument.documentElement,a!==null&&a.animate({opacity:[0,0],pointerEvents:["none","none"]},{duration:0,fill:"forwards",pseudoElement:"::view-transition-group("+l+")"})}e=t.containerInfo,e=e.nodeType===9?e.documentElement:e.ownerDocument.documentElement,e!==null&&e.style.viewTransitionName===""&&(e.style.viewTransitionName="none",e.animate({opacity:[0,0],pointerEvents:["none","none"]},{duration:0,fill:"forwards",pseudoElement:"::view-transition-group(root)"}),e.animate({width:[0,0],height:[0,0]},{duration:0,fill:"forwards",pseudoElement:"::view-transition"})),lc=!0}Aa=null;break;case 5:wl(t,e);break;case 4:o=ya,ya=!1,wl(t,e),ya&&(Pn=!0),ya=o;break;case 22:e.memoizedState===null&&(a.memoizedState!==null?ec(e,!1):wl(t,e));break;case 30:o=ya,l=Eg(),ya=!1,wl(t,e),ya&&(e.flags|=4);var i=e.memoizedProps,r=e.stateNode;t=qa(i,r),r=qa(a.memoizedProps,r);var n=Za(i.default,i.update);n==="none"?t=!1:(i=a.memoizedState,a.memoizedState=null,a=e.child,Yt=0,t=fm(e,a,t,r,n,i,!0),Yt!==(i===null?0:i.length)&&(e.flags|=32)),(e.flags&4)!==0&&t?(ai(e,e.memoizedProps.onUpdate),Aa=l):l!==null&&(l.push.apply(l,Aa),Aa=l),ya=(e.flags&32)!==0?!0:o;break;default:wl(t,e)}}function Sa(e,t){if(t.subtreeFlags&8772)for(t=t.child;t!==null;)n1(e,t.alternate,t),t=t.sibling}function lo(e,t){for(e=e.child;e!==null;){var a=e,o=t;switch(a.tag){case 0:case 11:case 14:case 15:Oo(4,a,a.return),lo(a,o);break;case 1:pt(a,a.return);var l=a.stateNode;typeof l.componentWillUnmount=="function"&&e1(a,a.return,l),lo(a,o);break;case 27:(o&2)!==0&&W1(a.stateNode,a.type,a.memoizedProps);case 5:pt(a,a.return),a.tag!==5&&a.tag!==27||$i(a),lo(a,o);break;case 6:$i(a);break;case 26:pt(a,a.return),l=a.stateNode,a.memoizedState!==null||l===null||le||l.parentNode.removeChild(l),lo(a,o);break;case 22:a.memoizedState===null&&lo(a,o);break;case 30:pt(a,a.return),lo(a,o);break;case 7:pt(a,a.return);default:lo(a,o)}e=e.sibling}}function ca(e,t,a){for(a=(t.subtreeFlags&8772)!==0?a:a&-2,t=t.child;t!==null;){var o=t.alternate,l=e,i=t,r=i.flags,n=(a&1)!==0;switch(i.tag){case 0:case 11:case 15:ca(l,i,a),zr(4,i);break;case 1:if(ca(l,i,a),o=i,l=o.stateNode,typeof l.componentDidMount=="function")try{l.componentDidMount()}catch(d){se(o,o.return,d)}if(o=i,l=o.updateQueue,l!==null){var s=o.stateNode;try{var u=l.shared.hiddenCallbacks;if(u!==null)for(l.shared.hiddenCallbacks=null,l=0;l<u.length;l++)sv(u[l],s)}catch(d){se(o,o.return,d)}}n&&r&64&&$v(i),ba(i,i.return);break;case 27:(a&2)!==0&&a1(i);case 5:i.tag!==5&&i.tag!==27||zg(i),ca(l,i,a),n&&o===null&&r&4&&Jf(i),ba(i,i.return);break;case 6:zg(i);break;case 26:s=i.stateNode,i.memoizedState!==null||s===null||nt||Ac(gr(s.ownerDocument),i.type,s),ca(l,i,a),n&&o===null&&r&4&&Jf(i),ba(i,i.return);break;case 12:ca(l,i,a);break;case 31:ca(l,i,a),n&&r&4&&c1(l,i);break;case 13:ca(l,i,a),n&&r&4&&m1(l,i);break;case 22:i.memoizedState===null&&ca(l,i,a),ba(i,i.return);break;case 30:ca(l,i,a),ba(i,i.return);break;case 7:ba(i,i.return);default:ca(l,i,a)}t=t.sibling}}function cm(e,t){var a=null;e!==null&&e.memoizedState!==null&&e.memoizedState.cachePool!==null&&(a=e.memoizedState.cachePool.pool),e=null,t.memoizedState!==null&&t.memoizedState.cachePool!==null&&(e=t.memoizedState.cachePool.pool),e!==a&&(e!=null&&e.refCount++,a!=null&&wr(a))}function mm(e,t){e=null,t.alternate!==null&&(e=t.alternate.memoizedState.cache),t=t.memoizedState.cache,t!==e&&(t.refCount++,e!=null&&wr(e))}function ta(e,t,a,o){var l=(a&335544064)===a;if(t.subtreeFlags&(l?10262:10256))for(t=t.child;t!==null;)h1(e,t,a,o),t=t.sibling;else l&&i1(t)}function h1(e,t,a,o){var l=(a&335544064)===a;l&&t.alternate===null&&t.return!==null&&t.return.alternate!==null&&bn(t);var i=t.flags;switch(t.tag){case 0:case 11:case 15:ta(e,t,a,o),i&2048&&zr(9,t);break;case 1:ta(e,t,a,o);break;case 3:ta(e,t,a,o),l&&lc&&(e=e.containerInfo,e=e.nodeType===9?e.body:e.nodeName==="HTML"?e.ownerDocument.body:e,e.style.viewTransitionName==="root"&&(e.style.viewTransitionName=""),e=e.ownerDocument.documentElement,e!==null&&e.style.viewTransitionName==="none"&&(e.style.viewTransitionName="")),i&2048&&(i=null,t.alternate!==null&&(i=t.alternate.memoizedState.cache),t=t.memoizedState.cache,t!==i&&(t.refCount++,i!=null&&wr(i)));break;case 12:if(i&2048){ta(e,t,a,o),i=t.stateNode;try{var r=t.memoizedProps,n=r.id,s=r.onPostCommit;typeof s=="function"&&s(n,t.alternate===null?"mount":"update",i.passiveEffectDuration,-0)}catch(u){se(t,t.return,u)}}else ta(e,t,a,o);break;case 31:ta(e,t,a,o);break;case 13:ta(e,t,a,o);break;case 23:break;case 22:r=t.stateNode,n=t.alternate,t.memoizedState!==null?(l&&n!==null&&n.memoizedState===null&&bn(n),r._visibility&2?ta(e,t,a,o):er(e,t)):(l&&n!==null&&n.memoizedState!==null&&bn(t),r._visibility&2?ta(e,t,a,o):(r._visibility|=2,zl(e,t,a,o,(t.subtreeFlags&10256)!==0||!1))),i&2048&&cm(n,t);break;case 24:ta(e,t,a,o),i&2048&&mm(t.alternate,t);break;case 30:l&&(i=t.alternate,i!==null&&(Ua(i.child,!0),Ua(t.child,!0))),ta(e,t,a,o);break;default:ta(e,t,a,o)}}function zl(e,t,a,o,l){for(l=l&&((t.subtreeFlags&10256)!==0||!1),t=t.child;t!==null;){var i=e,r=t,n=a,s=o,u=r.flags;switch(r.tag){case 0:case 11:case 15:zl(i,r,n,s,l),zr(8,r);break;case 23:break;case 22:var d=r.stateNode;r.memoizedState!==null?d._visibility&2?zl(i,r,n,s,l):er(i,r):(d._visibility|=2,zl(i,r,n,s,l)),l&&u&2048&&cm(r.alternate,r);break;case 24:zl(i,r,n,s,l),l&&u&2048&&mm(r.alternate,r);break;default:zl(i,r,n,s,l)}t=t.sibling}}function er(e,t){if(t.subtreeFlags&10256)for(t=t.child;t!==null;){var a=e,o=t,l=o.flags;switch(o.tag){case 22:er(a,o),l&2048&&cm(o.alternate,o);break;case 24:er(a,o),l&2048&&mm(o.alternate,o);break;default:er(a,o)}t=t.sibling}}var Ho=8192;function No(e,t,a){if(e.subtreeFlags&Ho)for(e=e.child;e!==null;)v1(e,t,a),e=e.sibling}function v1(e,t,a){switch(e.tag){case 26:No(e,t,a),e.flags&Ho&&(e.memoizedState!==null?Fb(a,ma,e.memoizedState,e.memoizedProps):(e=e.stateNode,(t&335544128)===t&&ah(a,e)));break;case 5:No(e,t,a),e.flags&Ho&&(e=e.stateNode,(t&335544128)===t&&ah(a,e));break;case 3:case 4:var o=ma;ma=gr(e.stateNode.containerInfo),No(e,t,a),ma=o;break;case 22:e.memoizedState===null&&(o=e.alternate,o!==null&&o.memoizedState!==null?(o=Ho,Ho=16777216,No(e,t,a),Ho=o):No(e,t,a));break;case 30:if((e.flags&Ho)!==0&&(o=e.memoizedProps.name,o!=null&&o!=="auto")){var l=e.stateNode;l.paired=null,Lt===null&&(Lt=new Map),Lt.set(o,l)}No(e,t,a);break;default:No(e,t,a)}}function _1(e){var t=e.alternate;if(t!==null&&(e=t.child,e!==null)){t.child=null;do t=e.sibling,e.sibling=null,e=t;while(e!==null)}}function Ni(e){var t=e.deletions;if((e.flags&16)!==0){if(t!==null)for(var a=0;a<t.length;a++){var o=t[a];st=o,y1(o,e)}_1(e)}if(e.subtreeFlags&10256)for(e=e.child;e!==null;)x1(e),e=e.sibling}function x1(e){switch(e.tag){case 0:case 11:case 15:Ni(e),e.flags&2048&&Oo(9,e,e.return);break;case 3:Ni(e);break;case 12:Ni(e);break;case 22:var t=e.stateNode;e.memoizedState!==null&&t._visibility&2&&(e.return===null||e.return.tag!==13)?(t._visibility&=-3,An(e)):Ni(e);break;default:Ni(e)}}function An(e){var t=e.deletions;if((e.flags&16)!==0){if(t!==null)for(var a=0;a<t.length;a++){var o=t[a];st=o,y1(o,e)}_1(e)}for(e=e.child;e!==null;){switch(t=e,t.tag){case 0:case 11:case 15:Oo(8,t,t.return),An(t);break;case 22:a=t.stateNode,a._visibility&2&&(a._visibility&=-3,An(t));break;default:An(t)}e=e.sibling}}function y1(e,t){for(;st!==null;){var a=st;switch(a.tag){case 0:case 11:case 15:Oo(8,a,t);break;case 23:case 22:if(a.memoizedState!==null&&a.memoizedState.cachePool!==null){var o=a.memoizedState.cachePool.pool;o!=null&&o.refCount++}break;case 24:wr(a.memoizedState.cache)}if(o=a.child,o!==null)o.return=a,st=o;else e:for(a=e;st!==null;){o=st;var l=o.sibling,i=o.return;if(u1(o),o===a){st=null;break e}if(l!==null){l.return=i,st=l;break e}st=i}}}var YS={getCacheForType:function(e){var t=ht(je),a=t.data.get(e);return a===void 0&&(a=e(),t.data.set(e,a)),a},cacheSignal:function(){return ht(je).controller.signal}},GS=typeof WeakMap=="function"?WeakMap:Map,te=0,fe=null,L=null,j=0,re=0,Qt=null,co=!1,pi=!1,dm=!1,ja=0,Re=0,Eo=0,Io=0,Wn=0,It=0,ti=0,tr=null,Nt=null,nc=!1,xs=0,S1=0,Jn=1/0,$n=null,So=null,Ee=0,pa=null,el=null,Ea=0,sc=0,uc=null,b1=null,Kl=null,Zl=null,Pl=null,ar=0,Cn=null;function Pt(){return(te&2)!==0&&j!==0?j&-j:N.T!==null?gm():Bh()}function A1(){if(It===0)if((j&536870912)===0||Q){var e=Lr;Lr<<=1,(Lr&3932160)===0&&(Lr=262144),It=e}else It=536870912;return e=yt.current,e!==null&&(e.flags|=32),It}function ai(e,t){if(t!=null){var a=e.stateNode,o=a.ref;o===null&&(o=a.ref=X1(qa(e.memoizedProps,a))),Zl===null&&(Zl=[]),Zl.push(t.bind(null,o))}}function Ht(e,t,a){(e===fe&&(re===2||re===9)||e.cancelPendingCommit!==null)&&(oi(e,0),mo(e,j,It,!1)),br(e,a),((te&2)===0||e!==fe)&&(e===fe&&((te&2)===0&&(Io|=a),Re===4&&mo(e,j,It,!1)),Ma(e))}function C1(e,t,a){if((te&6)!==0)throw Error(A(327));var o=!a&&(t&127)===0&&(t&e.expiredLanes)===0||Sr(e,t),l=o?kS(e,t):nf(e,t,!0),i=o;do{if(l===0){pi&&!o&&mo(e,t,0,!1);break}else{if(a=e.current.alternate,i&&!HS(a)){l=nf(e,t,!1),i=!1;continue}if(l===2){if(i=t,e.errorRecoveryDisabledLanes&i)var r=0;else r=e.pendingLanes&-536870913,r=r!==0?r:r&536870912?536870912:0;if(r!==0){t=r;e:{var n=e;l=tr;var s=n.current.memoizedState.isDehydrated;if(s&&(oi(n,r).flags|=256),r=nf(n,r,!1),r!==2&&r!==6){if(dm&&!s){n.errorRecoveryDisabledLanes|=i,Io|=i,l=4;break e}i=Nt,Nt=l,i!==null&&(Nt===null?Nt=i:Nt.push.apply(Nt,i))}l=r}if(i=!1,l!==2)continue}}if(l===1){oi(e,0),mo(e,t,0,!0);break}e:{switch(o=e,i=l,i){case 0:case 1:throw Error(A(345));case 4:if((t&4194048)!==t&&(t&62914560)!==t)break;case 6:mo(o,t,It,!co);break e;case 2:Nt=null;break;case 3:case 5:break;default:throw Error(A(329))}if((t&62914560)===t&&(l=xs+300-jt(),10<l)){if(mo(o,t,It,!co),is(o,0,!0)!==0)break e;Ea=t,o.timeoutHandle=vm(Tg.bind(null,o,a,Nt,$n,nc,t,It,Io,ti,co,i,"Throttled",-0,0),l);break e}Tg(o,a,Nt,$n,nc,t,It,Io,ti,co,i,null,-0,0)}}break}while(!0);Ma(e)}function Tg(e,t,a,o,l,i,r,n,s,u,d,p,c,h){e.timeoutHandle=-1;var y=t.subtreeFlags,x=(i&335544064)===i;if(p=null,(x||y&8192||(y&16785408)===16785408)&&(p={stylesheets:null,count:0,imgCount:0,imgBytes:0,suspenseyImages:[],waitingForImages:!0,waitingForViewTransition:!1,unsuspend:wa},Lt=null,v1(t,i,p),x&&(y=p,x=e.containerInfo,x=(x.nodeType===9?x:x.ownerDocument).__reactViewTransition,x!=null&&(y.count++,y.waitingForViewTransition=!0,y=hr.bind(y),x.finished.then(y,y))),y=(i&62914560)===i?xs-jt():(i&4194048)===i?S1-jt():0,y=kb(p,y),y!==null)){Ea=i,e.cancelPendingCommit=y(Dg.bind(null,e,t,i,a,o,l,r,n,s,u,d,p,null,c,h)),mo(e,i,r,!u);return}Dg(e,t,i,a,o,l,r,n,s,u,d,p)}function HS(e){for(var t=e;;){var a=t.tag;if((a===0||a===11||a===15)&&t.flags&16384&&(a=t.updateQueue,a!==null&&(a=a.stores,a!==null)))for(var o=0;o<a.length;o++){var l=a[o],i=l.getSnapshot;l=l.value;try{if(!Wt(i(),l))return!1}catch{return!1}}if(a=t.child,t.subtreeFlags&16384&&a!==null)a.return=t,t=a;else{if(t===e)break;for(;t.sibling===null;){if(t.return===null||t.return===e)return!0;t=t.return}t.sibling.return=t.return,t=t.sibling}}return!0}function mo(e,t,a,o){t=Sh(e,t),t&=~Wn,t&=~Io,e.suspendedLanes|=t,e.pingedLanes&=~t,o&&(e.warmLanes|=t),o=e.expirationTimes;for(var l=t;0<l;){var i=31-Zt(l),r=1<<i;o[i]=-1,l&=~r}a!==0&&Ah(e,a,t)}function ys(){return(te&6)===0?(Or(0,!1),!1):!0}function pm(){if(L!==null){if(re===0)var e=L.return;else e=L,Ha=il=null,Wc(e),Ll=null,ur=0,e=L;for(;e!==null;)Jv(e.alternate,e),e=e.return;L=null}}function oi(e,t){var a=e.timeoutHandle;return a!==-1&&(e.timeoutHandle=-1,nb(a)),a=e.cancelPendingCommit,a!==null&&(e.cancelPendingCommit=null,a()),Ea=0,pm(),fe=e,L=a=Fa(e.current,null),j=t,re=0,Qt=null,co=!1,pi=Sr(e,t),dm=!1,ti=It=Wn=Io=Eo=Re=0,Nt=tr=null,nc=!1,ja=Sh(e,t),fs(),a}function w1(e,t){F=null,N.H=Ln,t===mi||t===ds?(t=lg(),re=3):t===qc?(t=lg(),re=4):re=t===im?8:t!==null&&typeof t=="object"&&typeof t.then=="function"?6:1,Qt=t,L===null&&(Re=1,In(e,ra(t,e.current)))}function B1(){var e=yt.current;return e===null?!0:(j&4194048)===j?Bt===null:(j&62914560)===j||(j&536870912)!==0?e===Bt:!1}function z1(){var e=N.H;return N.H=Ln,e===null?Ln:e}function O1(){var e=N.A;return N.A=YS,e}function es(){Re=4,co||(j&4194048)!==j&&yt.current!==null||(pi=!0),(Eo&134217727)===0&&(Io&134217727)===0||fe===null||mo(fe,j,It,!1)}function nf(e,t,a){var o=te;te|=2;var l=z1(),i=O1();(fe!==e||j!==t)&&($n=null,oi(e,t)),t=!1;var r=Re;e:do try{if(re!==0&&L!==null){var n=L,s=Qt;switch(re){case 8:pm(),r=6;break e;case 3:case 2:case 9:case 6:yt.current===null&&(t=!0);var u=re;if(re=0,Qt=null,Fl(e,n,s,u),a&&pi){r=0;break e}break;default:u=re,re=0,Qt=null,Fl(e,n,s,u)}}FS(),r=Re;break}catch(d){w1(e,d)}while(!0);return t&&e.shellSuspendCounter++,Ha=il=null,te=o,N.H=l,N.A=i,L===null&&(fe=null,j=0,fs()),r}function FS(){for(;L!==null;)E1(L)}function kS(e,t){var a=te;te|=2;var o=z1(),l=O1();fe!==e||j!==t?($n=null,Jn=jt()+500,oi(e,t)):pi=Sr(e,t);e:do try{if(re!==0&&L!==null){t=L;var i=Qt;t:switch(re){case 1:re=0,Qt=null,Fl(e,t,i,1);break;case 2:case 9:if(og(i)){re=0,Qt=null,Mg(t);break}t=function(){re!==2&&re!==9||fe!==e||(re=7),Ma(e)},i.then(t,t);break e;case 3:re=7;break e;case 4:re=5;break e;case 7:og(i)?(re=0,Qt=null,Mg(t)):(re=0,Qt=null,Fl(e,t,i,7));break;case 5:var r=null;switch(L.tag){case 26:r=L.memoizedState;case 5:case 27:var n=L;if(r?e2(r):n.stateNode.complete){re=0,Qt=null;var s=n.sibling;if(s!==null)L=s;else{var u=n.return;u!==null?(L=u,Ss(u)):L=null}break t}}re=0,Qt=null,Fl(e,t,i,5);break;case 6:re=0,Qt=null,Fl(e,t,i,6);break;case 8:pm(),Re=6;break e;default:throw Error(A(462))}}QS();break}catch(d){w1(e,d)}while(!0);return Ha=il=null,N.H=o,N.A=l,te=a,L!==null?0:(fe=null,j=0,fs(),Re)}function QS(){for(;L!==null&&!iy();)E1(L)}function E1(e){var t=Wv(e.alternate,e,ja);e.memoizedProps=e.pendingProps,t===null?Ss(e):L=t}function Mg(e){var t=e,a=t.alternate;switch(t.tag){case 15:case 0:t=yg(a,t,t.pendingProps,t.type,void 0,j);break;case 11:t=yg(a,t,t.pendingProps,t.type.render,t.ref,j);break;case 5:Wc(t);var o=t;o===ft&&(Q?(Gn(o),o.tag===5&&o.stateNode!=null&&(ve=o.stateNode)):(Gn(o),Q=!0));default:Jv(a,t),t=L=$h(t,ja),t=Wv(a,t,ja)}e.memoizedProps=e.pendingProps,t===null?Ss(e):L=t}function Fl(e,t,a,o){Ha=il=null,Wc(t),Ll=null,ur=0;var l=t.return;try{if(ES(e,l,t,a,j)){Re=1,In(e,ra(a,e.current)),L=null;return}}catch(i){if(l!==null)throw L=l,i;Re=1,In(e,ra(a,e.current)),L=null;return}t.flags&32768?(Q||o===1?e=!0:pi||(j&536870912)!==0?e=!1:(co=e=!0,(o===2||o===9||o===3||o===6)&&(o=yt.current,o!==null&&o.tag===13&&(o.flags|=16384))),U1(t,e)):Ss(t)}function Ss(e){var t=e;do{if((t.flags&32768)!==0){U1(t,co);return}e=t.return;var a=DS(t.alternate,t,ja);if(a!==null){L=a;return}if(t=t.sibling,t!==null){L=t;return}L=t=e}while(t!==null);Re===0&&(Re=5)}function U1(e,t){do{var a=RS(e.alternate,e);if(a!==null){a.flags&=32767,L=a;return}if(a=e.return,a!==null&&(a.flags|=32768,a.subtreeFlags=0,a.deletions=null),!t&&(e=e.sibling,e!==null)){L=e;return}L=e=a}while(e!==null);Re=6,L=null}function Dg(e,t,a,o,l,i,r,n,s,u,d,p){e.cancelPendingCommit=null;do bs();while(Ee!==0);if((te&6)!==0)throw Error(A(327));if(t!==null){if(t===e.current)throw Error(A(177));e===fe&&(L=fe=null,j=0),el=t,pa=e,Ea=a,uc=l,b1=o,qS(e,t,a,r,n,s,p)}}function qS(e,t,a,o,l,i,r){var n=t.lanes|t.childLanes;if(sc=n,n|=Yc,gy(e,a,n,o,l,i),Zl=null,(a&335544064)===a?(Pl=vS(e),o=10262):(Pl=null,o=10256),(t.subtreeFlags&o)!==0||(t.flags&o)!==0?(e.callbackNode=null,e.callbackPriority=0,ZS(Dn,function(){return dc(),null})):(e.callbackNode=null,e.callbackPriority=0),Zn=!1,o=(t.flags&13878)!==0,(t.subtreeFlags&13878)!==0||o){o=N.T,N.T=null,l=ae.p,ae.p=2,i=te,te|=4;try{VS(e,t,a)}finally{te=i,ae.p=l,N.T=o}}Ee=1,Zn?Kl=db(r,e.containerInfo,Pl,fc,cc,LS,mc,dc,XS,null,null):(fc(),cc(),mc())}function XS(e){if(Ee!==0){var t=pa.onRecoverableError;t(e,{componentStack:null})}}function LS(){Ee===3&&(Ee=0,g1(el,pa),Ee=4)}function fc(){if(Ee===1){Ee=0;var e=pa,t=el,a=Ea,o=(t.flags&13878)!==0;if((t.subtreeFlags&13878)!==0||o){o=N.T,N.T=null;var l=ae.p;ae.p=2;var i=te;te|=4;try{qi=Pn=!1,d1(t,e,a),a=vc;var r=Lh(e.containerInfo),n=a.focusedElem,s=a.selectionRange;if(r!==n&&n&&n.ownerDocument&&Xh(n.ownerDocument.documentElement,n)){if(s!==null&&Nc(n)){var u=s.start,d=s.end;if(d===void 0&&(d=u),"selectionStart"in n)n.selectionStart=u,n.selectionEnd=Math.min(d,n.value.length);else{var p=n.ownerDocument||document,c=p&&p.defaultView||window;if(c.getSelection){var h=c.getSelection(),y=n.textContent.length,x=Math.min(s.start,y),v=s.end===void 0?x:Math.min(s.end,y);!h.extend&&x>v&&(r=v,v=x,x=r);var f=Z0(n,x),m=Z0(n,v);if(f&&m&&(h.rangeCount!==1||h.anchorNode!==f.node||h.anchorOffset!==f.offset||h.focusNode!==m.node||h.focusOffset!==m.offset)){var g=p.createRange();g.setStart(f.node,f.offset),h.removeAllRanges(),x>v?(h.addRange(g),h.extend(m.node,m.offset)):(g.setEnd(m.node,m.offset),h.addRange(g))}}}}for(p=[],h=n;h=h.parentNode;)h.nodeType===1&&p.push({element:h,left:h.scrollLeft,top:h.scrollTop});for(typeof n.focus=="function"&&n.focus(),n=0;n<p.length;n++){var _=p[n];_.element.scrollLeft=_.left,_.element.scrollTop=_.top}}si=!!hc,vc=hc=null}finally{te=i,ae.p=l,N.T=o}}e.current=t,Ee=2}}function cc(){if(Ee===2){Ee=0;var e=pa,t=el,a=(t.flags&8772)!==0;if((t.subtreeFlags&8772)!==0||a){a=N.T,N.T=null;var o=ae.p;ae.p=2;var l=te;te|=4;try{n1(e,t.alternate,t)}finally{te=l,ae.p=o,N.T=a}}Ee=3}}function mc(){if(Ee===4||Ee===3){Ee=0;var e=Kl;Kl=null,ry();var t=pa,a=el,o=Ea,l=b1,i=(o&335544064)===o?10262:10256;if((a.subtreeFlags&i)!==0||(a.flags&i)!==0?Ee=5:(Ee=0,el=pa=null,T1(t,t.pendingLanes)),i=t.pendingLanes,i===0&&(So=null),Uc(o),a=a.stateNode,Kt&&typeof Kt.onCommitFiberRoot=="function")try{Kt.onCommitFiberRoot(yr,a,void 0,(a.current.flags&128)===128)}catch{}if(l!==null){a=N.T,i=ae.p,ae.p=2,N.T=null;try{for(var r=t.onRecoverableError,n=0;n<l.length;n++){var s=l[n];r(s.value,{componentStack:s.stack})}}finally{N.T=a,ae.p=i}}if(l=Zl,r=Pl,Pl=null,l!==null&&(Zl=null,r===null&&(r=[]),e!==null))for(s=0;s<l.length;s++)a=(0,l[s])(r),a!==void 0&&e.finished.finally(a);(Ea&3)!==0&&bs(),Ma(t),i=t.pendingLanes,(o&261930)!==0&&(i&42)!==0?t===Cn?ar++:(ar=0,Cn=t):(ar=0,Cn=null),Or(0,!1)}}function T1(e,t){(e.pooledCacheLanes&=t)===0&&(t=e.pooledCache,t!=null&&(e.pooledCache=null,wr(t)))}function bs(){return Kl!==null&&(Kl.skipTransition(),Kl=null),fc(),cc(),mc(),dc()}function dc(){if(Ee!==5)return!1;var e=pa,t=sc;sc=0;var a=Uc(Ea),o=N.T,l=ae.p;try{ae.p=32>a?32:a,N.T=null,a=uc,uc=null;var i=pa,r=Ea;if(Ee=0,el=pa=null,Ea=0,(te&6)!==0)throw Error(A(331));var n=te;if(te|=4,x1(i.current),h1(i,i.current,r,a),te=n,Or(0,!1),Kt&&typeof Kt.onPostCommitFiberRoot=="function")try{Kt.onPostCommitFiberRoot(yr,i)}catch{}return!0}finally{ae.p=l,N.T=o,T1(e,t)}}function Rg(e,t,a){t=ra(a,t),t=If(e.stateNode,t,2),e=_o(e,t,2),e!==null&&(br(e,2),Ma(e))}function se(e,t,a){if(e.tag===3)Rg(e,e,a);else for(;t!==null;){if(t.tag===3){Rg(t,e,a);break}else if(t.tag===1){var o=t.stateNode;if(typeof t.type.getDerivedStateFromError=="function"||typeof o.componentDidCatch=="function"&&(So===null||!So.has(o))){e=ra(a,e),a=Iv(2),o=_o(t,a,2),o!==null&&(jv(a,o,t,e),br(o,2),Ma(o));break}}t=t.return}}function sf(e,t,a){var o=e.pingCache;if(o===null){o=e.pingCache=new GS;var l=new Set;o.set(t,l)}else l=o.get(t),l===void 0&&(l=new Set,o.set(t,l));l.has(a)||(dm=!0,l.add(a),e=IS.bind(null,e,t,a),t.then(e,e))}function IS(e,t,a){var o=e.pingCache;o!==null&&o.delete(t),e.pingedLanes|=e.suspendedLanes&a,e.warmLanes&=~a,fe===e&&(j&a)===a&&((Re===4||Re===3&&(j&62914560)===j&&300>jt()-xs)&&(te&2)===0?oi(e,0):Wn|=a,ti===j&&(ti=0)),Ma(e)}function M1(e,t){t===0&&(t=bh()),e=ll(e,t),e!==null&&(br(e,t),Ma(e))}function jS(e){var t=e.memoizedState,a=0;t!==null&&(a=t.retryLane),M1(e,a)}function KS(e,t){var a=0;switch(e.tag){case 31:case 13:var o=e.stateNode,l=e.memoizedState;l!==null&&(a=l.retryLane);break;case 19:o=e.stateNode;break;case 22:o=e.stateNode._retryCache;break;default:throw Error(A(314))}o!==null&&o.delete(t),M1(e,a)}function ZS(e,t){return Oc(e,t)}var li=null,Ol=null,pc=!1,ts=!1,uf=!1,po=0;function Ma(e){e!==Ol&&e.next===null&&(Ol===null?li=Ol=e:Ol=Ol.next=e),ts=!0,pc||(pc=!0,WS())}function Or(e,t){if(!uf&&ts){uf=!0;do for(var a=!1,o=li;o!==null;){if(!t)if(e!==0){var l=o.pendingLanes;if(l===0)var i=0;else{var r=o.suspendedLanes,n=o.pingedLanes;i=(1<<31-Zt(42|e)+1)-1,i&=l&~(r&~n),i=i&201326741?i&201326741|1:i?i|2:0}i!==0&&(a=!0,Vg(o,i))}else i=j,i=is(o,o===fe?i:0,o.cancelPendingCommit!==null||o.timeoutHandle!==-1),(i&3)===0||Sr(o,i)||(a=!0,Vg(o,i));o=o.next}while(a);uf=!1}}function PS(){D1()}function D1(){ts=pc=!1;var e=0;po!==0&&rb()&&(e=po);for(var t=jt(),a=null,o=li;o!==null;){var l=o.next,i=R1(o,t);i===0?(o.next=null,a===null?li=l:a.next=l,l===null&&(Ol=a)):(a=o,(e!==0||(i&3)!==0)&&(ts=!0)),o=l}Ee!==0&&Ee!==5||Or(e,!1),po!==0&&(po=0)}function R1(e,t){for(var a=e.suspendedLanes,o=e.pingedLanes,l=e.expirationTimes,i=e.pendingLanes&-62914561;0<i;){var r=31-Zt(i),n=1<<r,s=l[r];s===-1?((n&a)===0||(n&o)!==0)&&(l[r]=py(n,t)):s<=t&&(e.expiredLanes|=n),i&=~n}if(t=fe,a=j,a=is(e,e===t?a:0,e.cancelPendingCommit!==null||e.timeoutHandle!==-1),o=e.callbackNode,a===0||e===t&&(re===2||re===9)||e.cancelPendingCommit!==null)return o!==null&&o!==null&&Fu(o),e.callbackNode=null,e.callbackPriority=0;if((a&3)===0||Sr(e,a)){if(t=a&-a,t===e.callbackPriority)return t;switch(o!==null&&Fu(o),Uc(a)){case 2:case 8:a=xh;break;case 32:a=Dn;break;case 268435456:a=yh;break;default:a=Dn}return o=V1.bind(null,e),a=Oc(a,o),e.callbackPriority=t,e.callbackNode=a,t}return o!==null&&o!==null&&Fu(o),e.callbackPriority=2,e.callbackNode=null,2}function V1(e,t){if(Ee!==0&&Ee!==5)return e.callbackNode=null,e.callbackPriority=0,null;var a=e.callbackNode;if(bs()&&e.callbackNode!==a)return null;var o=j;return o=is(e,e===fe?o:0,e.cancelPendingCommit!==null||e.timeoutHandle!==-1),o===0?null:(C1(e,o,t),R1(e,jt()),e.callbackNode!=null&&e.callbackNode===a?V1.bind(null,e):null)}function Vg(e,t){if(bs())return null;C1(e,t,!0)}function WS(){sb(function(){(te&6)!==0?Oc(_h,PS):D1()})}function gm(){if(po===0){var e=Po;e===0&&(e=Xr,Xr<<=1,(Xr&261888)===0&&(Xr=256)),po=e}return po}function Ng(e){return e==null||typeof e=="symbol"||typeof e=="boolean"?null:typeof e=="function"?e:mn(e)}function JS(e,t,a,o,l){if(t==="submit"&&a&&a.stateNode===l){var i=Ng((l[kt]||null).action),r=o.submitter;r&&(t=(t=r[kt]||null)?Ng(t.formAction):r.getAttribute("formAction"),t!==null&&(i=t,r=null));var n=new ns("action","action",null,o,l);e.push({event:n,listeners:[{instance:null,listener:function(){if(o.defaultPrevented){if(po!==0){var s=new FormData(l,r);Xf(a,{pending:!0,data:s,method:l.method,action:i},null,s)}}else typeof i=="function"&&(n.preventDefault(),s=new FormData(l,r),Xf(a,{pending:!0,data:s,method:l.method,action:i},i,s))},currentTarget:l}]})}}for(rn=0;rn<Df.length;rn++)nn=Df[rn],Yg=nn.toLowerCase(),Gg=nn[0].toUpperCase()+nn.slice(1),ga(Yg,"on"+Gg);var nn,Yg,Gg,rn;ga(jh,"onAnimationEnd");ga(Kh,"onAnimationIteration");ga(Zh,"onAnimationStart");ga("dblclick","onDoubleClick");ga("focusin","onFocus");ga("focusout","onBlur");ga(uS,"onTransitionRun");ga(fS,"onTransitionStart");ga(cS,"onTransitionCancel");ga(Ph,"onTransitionEnd");Jl("onMouseEnter",["mouseout","mouseover"]);Jl("onMouseLeave",["mouseout","mouseover"]);Jl("onPointerEnter",["pointerout","pointerover"]);Jl("onPointerLeave",["pointerout","pointerover"]);al("onChange","change click focusin focusout input keydown keyup selectionchange".split(" "));al("onSelect","focusout contextmenu dragend focusin keydown keyup mousedown mouseup selectionchange".split(" "));al("onBeforeInput",["compositionend","keypress","textInput","paste"]);al("onCompositionEnd","compositionend focusout keydown keypress keyup mousedown".split(" "));al("onCompositionStart","compositionstart focusout keydown keypress keyup mousedown".split(" "));al("onCompositionUpdate","compositionupdate focusout keydown keypress keyup mousedown".split(" "));var mr="abort canplay canplaythrough durationchange emptied encrypted ended error loadeddata loadedmetadata loadstart pause play playing progress ratechange resize seeked seeking stalled suspend timeupdate volumechange waiting".split(" "),$S=new Set("beforetoggle cancel close invalid load scroll scrollend toggle".split(" ").concat(mr));function N1(e,t){t=(t&4)!==0;for(var a=0;a<e.length;a++){var o=e[a],l=o.event;o=o.listeners;e:{var i=void 0;if(t)for(var r=o.length-1;0<=r;r--){var n=o[r],s=n.instance,u=n.currentTarget;if(n=n.listener,s!==i&&l.isPropagationStopped())break e;i=n,l.currentTarget=u;try{i(l)}catch(d){Vn(d)}l.currentTarget=null,i=s}else for(r=0;r<o.length;r++){if(n=o[r],s=n.instance,u=n.currentTarget,n=n.listener,s!==i&&l.isPropagationStopped())break e;i=n,l.currentTarget=u;try{i(l)}catch(d){Vn(d)}l.currentTarget=null,i=s}}}}function X(e,t){var a=t[M0];a===void 0&&(a=t[M0]=new Set);var o=e+"__bubble";a.has(o)||(Y1(t,e,2,!1),a.add(o))}function ff(e,t,a){var o=0;t&&(o|=4),Y1(a,e,o,t)}var sn="_reactListening"+Math.random().toString(36).slice(2);function hm(e){if(!e[sn]){e[sn]=!0,Oh.forEach(function(a){a!=="selectionchange"&&($S.has(a)||ff(a,!1,e),ff(a,!0,e))});var t=e.nodeType===9?e:e.ownerDocument;t===null||t[sn]||(t[sn]=!0,ff("selectionchange",!1,t))}}function Y1(e,t,a,o){switch(n2(t)){case 2:var l=Lb;break;case 8:l=Ib;break;default:l=Am}a=l.bind(null,t,a,e),l=void 0,!Ef||t!=="touchstart"&&t!=="touchmove"&&t!=="wheel"||(l=!0),o?l!==void 0?e.addEventListener(t,a,{capture:!0,passive:l}):e.addEventListener(t,a,!0):l!==void 0?e.addEventListener(t,a,{passive:l}):e.addEventListener(t,a,!1)}function cf(e,t,a,o,l){var i=o;if((t&1)===0&&(t&2)===0&&o!==null)e:for(;;){if(o===null)return;var r=o.tag;if(r===3||r===4){var n=o.stateNode.containerInfo;if(n===l)break;if(r===4)for(r=o.return;r!==null;){var s=r.tag;if((s===3||s===4)&&r.stateNode.containerInfo===l)return;r=r.return}for(;n!==null;){if(r=Fo(n),r===null)return;if(s=r.tag,s===5||s===6||s===26||s===27){o=i=r;continue e}n=n.parentNode}}o=o.return}Nh(function(){var u=i,d=Mc(a),p=[];e:{var c=Wh.get(e);if(c!==void 0){var h=ns,y=e;switch(e){case"keypress":if(pn(a)===0)break e;case"keydown":case"keyup":h=Hy;break;case"focusin":y="focus",h=Iu;break;case"focusout":y="blur",h=Iu;break;case"beforeblur":case"afterblur":h=Iu;break;case"click":if(a.button===2)break e;case"auxclick":case"dblclick":case"mousedown":case"mousemove":case"mouseup":case"mouseout":case"mouseover":case"contextmenu":h=F0;break;case"drag":case"dragend":case"dragenter":case"dragexit":case"dragleave":case"dragover":case"dragstart":case"drop":h=zy;break;case"touchcancel":case"touchend":case"touchmove":case"touchstart":h=Xy;break;case jh:case Kh:case Zh:h=Uy;break;case Ph:h=Iy;break;case"scroll":case"scrollend":h=wy;break;case"wheel":h=Ky;break;case"copy":case"cut":case"paste":h=My;break;case"gotpointercapture":case"lostpointercapture":case"pointercancel":case"pointerdown":case"pointermove":case"pointerout":case"pointerover":case"pointerup":h=Q0;break;case"submit":h=Qy;break;case"toggle":case"beforetoggle":h=Py}var x=(t&4)!==0,v=!x&&(e==="scroll"||e==="scrollend"),f=x?c!==null?c+"Capture":null:c;x=[];for(var m=u,g;m!==null;){var _=m;if(g=_.stateNode,_=_.tag,_!==5&&_!==26&&_!==27||g===null||f===null||(_=lr(m,f),_!=null&&x.push(dr(m,_,g))),v)break;m=m.return}0<x.length&&(c=new h(c,y,null,a,d),p.push({event:c,listeners:x}))}}if((t&7)===0){e:{if(h=e==="mouseover"||e==="pointerover",c=e==="mouseout"||e==="pointerout",h&&a!==Of&&(y=a.relatedTarget||a.fromElement)&&(Fo(y)||y[fi]))break e;(c||h)&&(y=d.window===d?d:(h=d.ownerDocument)?h.defaultView||h.parentWindow:window,c?(h=a.relatedTarget||a.toElement,c=u,h=h?Fo(h):null,h!==null&&(v=xr(h),x=h.tag,h!==v||x!==5&&x!==27&&x!==6)&&(h=null)):(c=null,h=u),c!==h&&(x=F0,_="onMouseLeave",f="onMouseEnter",m="mouse",(e==="pointerout"||e==="pointerover")&&(x=Q0,_="onPointerLeave",f="onPointerEnter",m="pointer"),v=c==null?y:ki(c),g=h==null?y:ki(h),y=new x(_,m+"leave",c,a,d),y.target=v,y.relatedTarget=g,_=null,Fo(d)===u&&(x=new x(f,m+"enter",h,a,d),x.target=g,x.relatedTarget=v,_=x),v=_,x=c&&h?hf(c,h,eb):null,c!==null&&Hg(p,y,c,x,!1),h!==null&&v!==null&&Hg(p,v,h,x,!0)))}e:{if(c=u?ki(u):window,h=c.nodeName&&c.nodeName.toLowerCase(),h==="select"||h==="input"&&c.type==="file")var S=I0;else if(L0(c))if(Qh)S=rS;else{S=lS;var C=oS}else h=c.nodeName,!h||h.toLowerCase()!=="input"||c.type!=="checkbox"&&c.type!=="radio"?u&&Tc(u.elementType)&&(S=I0):S=iS;if(S&&(S=S(e,u))){kh(p,S,a,d);break e}C&&C(e,c,u)}switch(C=u?ki(u):window,e){case"focusin":(L0(C)||C.contentEditable==="true")&&(Rl=C,Tf=u,Ii=null);break;case"focusout":Ii=Tf=Rl=null;break;case"mousedown":Mf=!0;break;case"contextmenu":case"mouseup":case"dragend":Mf=!1,P0(p,a,d);break;case"selectionchange":if(sS)break;case"keydown":case"keyup":P0(p,a,d)}var b;if(Vc)e:{switch(e){case"compositionstart":var z="onCompositionStart";break e;case"compositionend":z="onCompositionEnd";break e;case"compositionupdate":z="onCompositionUpdate";break e}z=void 0}else Dl?Hh(e,a)&&(z="onCompositionEnd"):e==="keydown"&&a.keyCode===229&&(z="onCompositionStart");z&&(Gh&&a.locale!=="ko"&&(Dl||z!=="onCompositionStart"?z==="onCompositionEnd"&&Dl&&(b=Yh()):(uo=d,Dc="value"in uo?uo.value:uo.textContent,Dl=!0)),C=as(u,z),0<C.length&&(z=new k0(z,e,null,a,d),p.push({event:z,listeners:C}),b?z.data=b:(b=Fh(a),b!==null&&(z.data=b)))),(b=Jy?$y(e,a):eS(e,a))&&(z=as(u,"onBeforeInput"),0<z.length&&(C=new k0("onBeforeInput","beforeinput",null,a,d),p.push({event:C,listeners:z}),C.data=b)),JS(p,e,u,a,d)}N1(p,t)})}function dr(e,t,a){return{instance:e,listener:t,currentTarget:a}}function as(e,t){for(var a=t+"Capture",o=[];e!==null;){var l=e,i=l.stateNode;if(l=l.tag,l!==5&&l!==26&&l!==27||i===null||(l=lr(e,a),l!=null&&o.unshift(dr(e,l,i)),l=lr(e,t),l!=null&&o.push(dr(e,l,i))),e.tag===3)return o;e=e.return}return[]}function eb(e){if(e===null)return null;do e=e.return;while(e&&e.tag!==5&&e.tag!==27);return e||null}function Hg(e,t,a,o,l){for(var i=t._reactName,r=[];a!==null&&a!==o;){var n=a,s=n.alternate,u=n.stateNode;if(n=n.tag,s!==null&&s===o)break;n!==5&&n!==26&&n!==27||u===null||(s=u,l?(u=lr(a,i),u!=null&&r.unshift(dr(a,u,s))):l||(u=lr(a,i),u!=null&&r.push(dr(a,u,s)))),a=a.return}r.length!==0&&e.push({event:t,listeners:r})}var tb=/\r\n?/g,ab=/\u0000|\uFFFD/g;function Fg(e){return(typeof e=="string"?e:""+e).replace(tb,`
`).replace(ab,"")}function G1(e,t){return t=Fg(t),Fg(e)===t}function ne(e,t,a,o,l,i){switch(a){case"children":if(typeof o=="string")t==="body"||t==="textarea"&&o===""||$l(e,o);else if(typeof o=="number"||typeof o=="bigint")t!=="body"&&$l(e,""+o);else return;break;case"className":jr(e,"class",o);break;case"tabIndex":jr(e,"tabindex",o);break;case"dir":case"role":case"viewBox":case"width":case"height":jr(e,a,o);break;case"style":Vh(e,o,i);return;case"data":if(t!=="object"){jr(e,"data",o);break}case"src":case"href":if(o===""&&(t!=="a"||a!=="href")){e.removeAttribute(a);break}if(o==null||typeof o=="function"||typeof o=="symbol"||typeof o=="boolean"){e.removeAttribute(a);break}o=mn(o),e.setAttribute(a,o);break;case"action":case"formAction":if(typeof o=="function"){e.setAttribute(a,"javascript:throw new Error('A React form was unexpectedly submitted. If you called form.submit() manually, consider using form.requestSubmit() instead. If you\\'re trying to use event.stopPropagation() in a submit event handler, consider also calling event.preventDefault().')");break}else typeof i=="function"&&(a==="formAction"?(t!=="input"&&ne(e,t,"name",l.name,l,null),ne(e,t,"formEncType",l.formEncType,l,null),ne(e,t,"formMethod",l.formMethod,l,null),ne(e,t,"formTarget",l.formTarget,l,null)):(ne(e,t,"encType",l.encType,l,null),ne(e,t,"method",l.method,l,null),ne(e,t,"target",l.target,l,null)));if(o==null||typeof o=="symbol"||typeof o=="boolean"){e.removeAttribute(a);break}o=mn(o),e.setAttribute(a,o);break;case"onClick":o!=null&&(e.onclick=wa);return;case"onScroll":o!=null&&X("scroll",e);return;case"onScrollEnd":o!=null&&X("scrollend",e);return;case"dangerouslySetInnerHTML":if(o!=null){if(typeof o!="object"||!("__html"in o))throw Error(A(61));if(a=o.__html,a!=null){if(l.children!=null)throw Error(A(60));i?.__html!==a&&(e.innerHTML=a)}}break;case"multiple":e.multiple=o&&typeof o!="function"&&typeof o!="symbol";break;case"muted":e.muted=o&&typeof o!="function"&&typeof o!="symbol";break;case"suppressContentEditableWarning":case"suppressHydrationWarning":case"defaultValue":case"defaultChecked":case"innerHTML":case"ref":break;case"autoFocus":break;case"xlinkHref":if(o==null||typeof o=="function"||typeof o=="boolean"||typeof o=="symbol"){e.removeAttribute("xlink:href");break}a=mn(o),e.setAttributeNS("http://www.w3.org/1999/xlink","xlink:href",a);break;case"contentEditable":case"spellCheck":case"draggable":case"value":case"autoReverse":case"externalResourcesRequired":case"focusable":case"preserveAlpha":o!=null&&typeof o!="function"&&typeof o!="symbol"?e.setAttribute(a,o):e.removeAttribute(a);break;case"inert":case"allowFullScreen":case"async":case"autoPlay":case"controls":case"credentialless":case"default":case"defer":case"disabled":case"disablePictureInPicture":case"disableRemotePlayback":case"formNoValidate":case"hidden":case"loop":case"noModule":case"noValidate":case"open":case"playsInline":case"readOnly":case"required":case"reversed":case"scoped":case"seamless":case"itemScope":o&&typeof o!="function"&&typeof o!="symbol"?e.setAttribute(a,""):e.removeAttribute(a);break;case"capture":case"download":o===!0?e.setAttribute(a,""):o!==!1&&o!=null&&typeof o!="function"&&typeof o!="symbol"?e.setAttribute(a,o):e.removeAttribute(a);break;case"cols":case"rows":case"size":case"span":o!=null&&typeof o!="function"&&typeof o!="symbol"&&!isNaN(o)&&1<=o?e.setAttribute(a,o):e.removeAttribute(a);break;case"rowSpan":case"start":o==null||typeof o=="function"||typeof o=="symbol"||isNaN(o)?e.removeAttribute(a):e.setAttribute(a,o);break;case"popover":X("beforetoggle",e),X("toggle",e),cn(e,"popover",o);break;case"xlinkActuate":Na(e,"http://www.w3.org/1999/xlink","xlink:actuate",o);break;case"xlinkArcrole":Na(e,"http://www.w3.org/1999/xlink","xlink:arcrole",o);break;case"xlinkRole":Na(e,"http://www.w3.org/1999/xlink","xlink:role",o);break;case"xlinkShow":Na(e,"http://www.w3.org/1999/xlink","xlink:show",o);break;case"xlinkTitle":Na(e,"http://www.w3.org/1999/xlink","xlink:title",o);break;case"xlinkType":Na(e,"http://www.w3.org/1999/xlink","xlink:type",o);break;case"xmlBase":Na(e,"http://www.w3.org/XML/1998/namespace","xml:base",o);break;case"xmlLang":Na(e,"http://www.w3.org/XML/1998/namespace","xml:lang",o);break;case"xmlSpace":Na(e,"http://www.w3.org/XML/1998/namespace","xml:space",o);break;case"is":cn(e,"is",o);break;case"innerText":case"textContent":return;default:if(!(2<a.length)||a[0]!=="o"&&a[0]!=="O"||a[1]!=="n"&&a[1]!=="N")a=Ay.get(a)||a,cn(e,a,o);else return}ee=!0}function gc(e,t,a,o,l,i){switch(a){case"style":Vh(e,o,i);return;case"dangerouslySetInnerHTML":if(o!=null){if(typeof o!="object"||!("__html"in o))throw Error(A(61));if(a=o.__html,a!=null){if(l.children!=null)throw Error(A(60));i?.__html!==a&&(e.innerHTML=a)}}break;case"children":if(typeof o=="string")$l(e,o);else if(typeof o=="number"||typeof o=="bigint")$l(e,""+o);else return;break;case"onScroll":o!=null&&X("scroll",e);return;case"onScrollEnd":o!=null&&X("scrollend",e);return;case"onClick":o!=null&&(e.onclick=wa);return;case"suppressContentEditableWarning":case"suppressHydrationWarning":case"innerHTML":case"ref":return;case"innerText":case"textContent":return;default:if(!Eh.hasOwnProperty(a))e:{if(a[0]==="o"&&a[1]==="n"&&(l=a.endsWith("Capture"),i=a.slice(2,l?a.length-7:void 0),t=e[kt]||null,t=t!=null?t[a]:null,typeof t=="function"&&e.removeEventListener(i,t,l),typeof o=="function")){typeof t!="function"&&t!==null&&(a in e?e[a]=null:e.hasAttribute(a)&&e.removeAttribute(a)),e.addEventListener(i,o,l);break e}ee=!0,a in e?e[a]=o:o===!0?e.setAttribute(a,""):cn(e,a,o)}return}ee=!0}function xt(e,t,a){switch(t){case"div":case"span":case"svg":case"path":case"a":case"g":case"p":case"li":break;case"img":X("error",e),X("load",e);var o=!1,l=!1,i;for(i in a)if(a.hasOwnProperty(i)){var r=a[i];if(r!=null)switch(i){case"src":o=!0;break;case"srcSet":l=!0;break;case"children":case"dangerouslySetInnerHTML":throw Error(A(137,t));default:ne(e,t,i,r,a,null)}}l&&ne(e,t,"srcSet",a.srcSet,a,null),o&&ne(e,t,"src",a.src,a,null);return;case"input":X("invalid",e);var n=i=r=l=null,s=null,u=null;for(o in a)if(a.hasOwnProperty(o)){var d=a[o];if(d!=null)switch(o){case"name":l=d;break;case"type":r=d;break;case"checked":s=d;break;case"defaultChecked":u=d;break;case"value":i=d;break;case"defaultValue":n=d;break;case"children":case"dangerouslySetInnerHTML":if(d!=null)throw Error(A(137,t));break;default:ne(e,t,o,d,a,null)}}Mh(e,i,n,s,u,r,l,!1);return;case"select":X("invalid",e),o=r=i=null;for(l in a)if(a.hasOwnProperty(l)&&(n=a[l],n!=null))switch(l){case"value":i=n;break;case"defaultValue":r=n;break;case"multiple":o=n;default:ne(e,t,l,n,a,null)}t=i,a=r,e.multiple=!!o,t!=null?Ql(e,!!o,t,!1):a!=null&&Ql(e,!!o,a,!0);return;case"textarea":X("invalid",e),i=l=o=null;for(r in a)if(a.hasOwnProperty(r)&&(n=a[r],n!=null))switch(r){case"value":o=n;break;case"defaultValue":l=n;break;case"children":i=n;break;case"dangerouslySetInnerHTML":if(n!=null)throw Error(A(91));break;default:ne(e,t,r,n,a,null)}Rh(e,o,l,i);return;case"option":for(s in a)a.hasOwnProperty(s)&&(o=a[s],o!=null)&&(s==="selected"?e.selected=o&&typeof o!="function"&&typeof o!="symbol":ne(e,t,s,o,a,null));return;case"dialog":X("beforetoggle",e),X("toggle",e),X("cancel",e),X("close",e);break;case"iframe":case"object":X("load",e);break;case"video":case"audio":for(o=0;o<mr.length;o++)X(mr[o],e);break;case"image":X("error",e),X("load",e);break;case"details":X("toggle",e);break;case"embed":case"source":case"link":X("error",e),X("load",e);case"area":case"base":case"br":case"col":case"hr":case"keygen":case"meta":case"param":case"track":case"wbr":case"menuitem":for(u in a)if(a.hasOwnProperty(u)&&(o=a[u],o!=null))switch(u){case"children":case"dangerouslySetInnerHTML":throw Error(A(137,t));default:ne(e,t,u,o,a,null)}return;default:if(Tc(t)){for(d in a)a.hasOwnProperty(d)&&(o=a[d],o!==void 0&&gc(e,t,d,o,a,void 0));return}}for(n in a)a.hasOwnProperty(n)&&(o=a[n],o!=null&&ne(e,t,n,o,a,null))}var ob={};function lb(e,t,a,o){switch(t){case"div":case"span":case"svg":case"path":case"a":case"g":case"p":case"li":break;case"input":var l=null,i=null,r=null,n=null,s=null,u=null,d=null;for(h in a){var p=a[h];if(a.hasOwnProperty(h)&&p!=null)switch(h){case"checked":break;case"value":break;case"defaultValue":s=p;default:o.hasOwnProperty(h)||ne(e,t,h,null,o,p)}}for(var c in o){var h=o[c];if(p=a[c],o.hasOwnProperty(c)&&(h!=null||p!=null))switch(c){case"type":h!==p&&(ee=!0),i=h;break;case"name":h!==p&&(ee=!0),l=h;break;case"checked":h!==p&&(ee=!0),u=h;break;case"defaultChecked":h!==p&&(ee=!0),d=h;break;case"value":h!==p&&(ee=!0),r=h;break;case"defaultValue":h!==p&&(ee=!0),n=h;break;case"children":case"dangerouslySetInnerHTML":if(h!=null)throw Error(A(137,t));break;default:h!==p&&ne(e,t,c,h,o,p)}}zf(e,r,n,s,u,d,i,l);return;case"select":h=r=n=c=null;for(i in a)if(s=a[i],a.hasOwnProperty(i)&&s!=null)switch(i){case"value":break;case"multiple":h=s;default:o.hasOwnProperty(i)||ne(e,t,i,null,o,s)}for(l in o)if(i=o[l],s=a[l],o.hasOwnProperty(l)&&(i!=null||s!=null))switch(l){case"value":i!==s&&(ee=!0),c=i;break;case"defaultValue":i!==s&&(ee=!0),n=i;break;case"multiple":i!==s&&(ee=!0),r=i;default:i!==s&&ne(e,t,l,i,o,s)}t=n,a=r,o=h,c!=null?Ql(e,!!a,c,!1):!!o!=!!a&&(t!=null?Ql(e,!!a,t,!0):Ql(e,!!a,a?[]:"",!1));return;case"textarea":h=c=null;for(n in a)if(l=a[n],a.hasOwnProperty(n)&&l!=null&&!o.hasOwnProperty(n))switch(n){case"value":break;case"children":break;default:ne(e,t,n,null,o,l)}for(r in o)if(l=o[r],i=a[r],o.hasOwnProperty(r)&&(l!=null||i!=null))switch(r){case"value":l!==i&&(ee=!0),c=l;break;case"defaultValue":l!==i&&(ee=!0),h=l;break;case"children":break;case"dangerouslySetInnerHTML":if(l!=null)throw Error(A(91));break;default:l!==i&&ne(e,t,r,l,o,i)}Dh(e,c,h);return;case"option":for(var y in a)c=a[y],a.hasOwnProperty(y)&&c!=null&&!o.hasOwnProperty(y)&&(y==="selected"?e.selected=!1:ne(e,t,y,null,o,c));for(s in o)c=o[s],h=a[s],o.hasOwnProperty(s)&&c!==h&&(c!=null||h!=null)&&(s==="selected"?(c!==h&&(ee=!0),e.selected=c&&typeof c!="function"&&typeof c!="symbol"):ne(e,t,s,c,o,h));return;case"img":case"link":case"area":case"base":case"br":case"col":case"embed":case"hr":case"keygen":case"meta":case"param":case"source":case"track":case"wbr":case"menuitem":for(var x in a)c=a[x],a.hasOwnProperty(x)&&c!=null&&!o.hasOwnProperty(x)&&ne(e,t,x,null,o,c);for(u in o)if(c=o[u],h=a[u],o.hasOwnProperty(u)&&c!==h&&(c!=null||h!=null))switch(u){case"children":case"dangerouslySetInnerHTML":if(c!=null)throw Error(A(137,t));break;default:ne(e,t,u,c,o,h)}return;default:if(Tc(t)){for(var v in a)c=a[v],a.hasOwnProperty(v)&&c!==void 0&&!o.hasOwnProperty(v)&&gc(e,t,v,void 0,o,c);for(d in o)c=o[d],h=a[d],!o.hasOwnProperty(d)||c===h||c===void 0&&h===void 0||gc(e,t,d,c,o,h);return}}for(var f in a)c=a[f],a.hasOwnProperty(f)&&c!=null&&!o.hasOwnProperty(f)&&ne(e,t,f,null,o,c);for(p in o)c=o[p],h=a[p],!o.hasOwnProperty(p)||c===h||c==null&&h==null||ne(e,t,p,c,o,h)}function kg(e){switch(e){case"css":case"script":case"font":case"img":case"image":case"input":case"link":return!0;default:return!1}}function ib(){if(typeof performance.getEntriesByType=="function"){for(var e=0,t=0,a=performance.getEntriesByType("resource"),o=0;o<a.length;o++){var l=a[o],i=l.transferSize,r=l.initiatorType,n=l.duration;if(i&&n&&kg(r)){for(r=0,n=l.responseEnd,o+=1;o<a.length;o++){var s=a[o],u=s.startTime;if(u>n)break;var d=s.transferSize,p=s.initiatorType;d&&kg(p)&&(s=s.responseEnd,r+=d*(s<n?1:(n-u)/(s-u)))}if(--o,t+=8*(i+r)/(l.duration/1e3),e++,10<e)break}}if(0<e)return t/e/1e6}return navigator.connection&&(e=navigator.connection.downlink,typeof e=="number")?e:5}var hc=null,vc=null;function pr(e){return e.nodeType===9?e:e.ownerDocument}function Qg(e){switch(e){case"http://www.w3.org/2000/svg":return 1;case"http://www.w3.org/1998/Math/MathML":return 2;default:return 0}}function H1(e,t){if(e===0)switch(t){case"svg":return 1;case"math":return 2;default:return 0}return e===1&&t==="foreignObject"?0:e}function F1(e,t,a,o){return a=pr(a).createElement(e),a[gt]=o,a[kt]=t,xt(a,e,t),ut(a),a}function _c(e,t){return e==="textarea"||e==="noscript"||typeof t.children=="string"||typeof t.children=="number"||typeof t.children=="bigint"||typeof t.dangerouslySetInnerHTML=="object"&&t.dangerouslySetInnerHTML!==null&&t.dangerouslySetInnerHTML.__html!=null}var mf=null;function rb(){var e=window.event;return e&&e.type==="popstate"?e===mf?!1:(mf=e,!0):(mf=null,!1)}var vm=typeof setTimeout=="function"?setTimeout:void 0,nb=typeof clearTimeout=="function"?clearTimeout:void 0,qg=typeof Promise=="function"?Promise:void 0,Xg=typeof requestAnimationFrame=="function"?requestAnimationFrame:vm,sb=typeof queueMicrotask=="function"?queueMicrotask:typeof qg<"u"?function(e){return qg.resolve(null).then(e).catch(ub)}:vm;function ub(e){setTimeout(function(){throw e})}function To(e){return e==="head"}function Lg(e,t){var a=t,o=0;do{var l=a.nextSibling;if(e.removeChild(a),l&&l.nodeType===8)if(a=l.data,a==="/$"||a==="/&"){if(o===0){e.removeChild(l),ui(t);return}o--}else if(a==="$"||a==="$?"||a==="$~"||a==="$!"||a==="&")o++;else if(a==="html")pf(e.ownerDocument.documentElement);else if(a==="head"){a=e.ownerDocument.head,pf(a);for(var i=a.firstChild;i;){var r=i.nextSibling,n=i.nodeName;i[Ar]||n==="SCRIPT"||n==="STYLE"||n==="LINK"&&i.rel.toLowerCase()==="stylesheet"||a.removeChild(i),i=r}}else a==="body"&&pf(e.ownerDocument.body);a=l}while(a);ui(t)}function Ig(e,t){var a=e;e=0;do{var o=a.nextSibling;if(a.nodeType===1?t?(a._stashedDisplay=a.style.display,a.style.display="none"):(a.style.display=a._stashedDisplay||"",a.getAttribute("style")===""&&a.removeAttribute("style")):a.nodeType===3&&(t?(a._stashedText=a.nodeValue,a.nodeValue=""):a.nodeValue=a._stashedText||""),o&&o.nodeType===8)if(a=o.data,a==="/$"){if(e===0)break;e--}else a!=="$"&&a!=="$?"&&a!=="$~"&&a!=="$!"||e++;a=o}while(a)}function k1(e,t,a){if(t=CSS.escape(t)!==t?"r-"+btoa(t).replace(/=/g,""):t,e.style.viewTransitionName=t,a!=null&&(e.style.viewTransitionClass=a),a=getComputedStyle(e),a.display==="inline"){if(t=e.getClientRects(),t.length===1)var o=1;else for(var l=o=0;l<t.length;l++){var i=t[l];0<i.width&&0<i.height&&o++}o===1&&(e=e.style,e.display=t.length===1?"inline-block":"block",e.marginTop="-"+a.paddingTop,e.marginBottom="-"+a.paddingBottom)}}function Q1(e,t){e=e.style,t=t.style;var a=t!=null?t.hasOwnProperty("viewTransitionName")?t.viewTransitionName:t.hasOwnProperty("view-transition-name")?t["view-transition-name"]:null:null;e.viewTransitionName=a==null||typeof a=="boolean"?"":(""+a).trim(),a=t!=null?t.hasOwnProperty("viewTransitionClass")?t.viewTransitionClass:t.hasOwnProperty("view-transition-class")?t["view-transition-class"]:null:null,e.viewTransitionClass=a==null||typeof a=="boolean"?"":(""+a).trim(),e.display==="inline-block"&&(t==null?e.display=e.margin="":(a=t.display,e.display=a==null||typeof a=="boolean"?"":a,a=t.margin,a!=null?e.margin=a:(a=t.hasOwnProperty("marginTop")?t.marginTop:t["margin-top"],e.marginTop=a==null||typeof a=="boolean"?"":a,t=t.hasOwnProperty("marginBottom")?t.marginBottom:t["margin-bottom"],e.marginBottom=t==null||typeof t=="boolean"?"":t)))}function q1(e,t,a){return a=a.ownerDocument.defaultView,{rect:e,abs:t.position==="absolute"||t.position==="fixed",clip:t.clipPath!=="none"||t.overflow!=="visible"||t.filter!=="none"||t.mask!=="none"||t.mask!=="none"||t.borderRadius!=="0px",view:0<=e.bottom&&0<=e.right&&e.top<=a.innerHeight&&e.left<=a.innerWidth}}function xc(e){var t=e.getBoundingClientRect(),a=getComputedStyle(e);return q1(t,a,e)}function fb(e){var t=e.getBoundingClientRect();t=new DOMRect(t.x+2e4,t.y+2e4,t.width,t.height);var a=getComputedStyle(e);return q1(t,a,e)}function cb(e){return e.documentElement.clientHeight}function mb(e){this.addEventListener("load",e),this.addEventListener("error",e)}function db(e,t,a,o,l,i,r,n,s){var u=t.nodeType===9?t:t.ownerDocument;try{var d=u.startViewTransition({update:function(){var c=u.defaultView,h=c.navigation&&c.navigation.transition,y=u.fonts.status;o();var x=[];if(y==="loaded"&&(cb(u),u.fonts.status==="loading"&&x.push(u.fonts.ready)),y=x.length,e!==null)for(var v=e.suspenseyImages,f=0,m=0;m<v.length;m++){var g=v[m];if(!g.complete){var _=g.getBoundingClientRect();if(0<_.bottom&&0<_.right&&_.top<c.innerHeight&&_.left<c.innerWidth){if(f+=t2(g),f>zn){x.length=y;break}g=new Promise(mb.bind(g)),x.push(g)}}}if(0<x.length)return c=Promise.race([Promise.all(x),new Promise(function(S){return setTimeout(S,500)})]).then(l,l),(h?Promise.allSettled([h.finished,c]):c).then(i,i);if(l(),h)return h.finished.then(i,i);i()},types:a});u.__reactViewTransition=d;var p=[];return d.ready.then(function(){for(var c=u.documentElement.getAnimations({subtree:!0}),h=0;h<c.length;h++){var y=c[h],x=y.effect,v=x.pseudoElement;if(v!=null&&v.startsWith("::view-transition")){p.push(y),y=x.getKeyframes();for(var f=v=void 0,m=!0,g=0;g<y.length;g++){var _=y[g],S=_.width;if(v===void 0)v=S;else if(v!==S){m=!1;break}if(S=_.height,f===void 0)f=S;else if(f!==S){m=!1;break}delete _.width,delete _.height,_.transform==="none"&&delete _.transform}m&&v!==void 0&&f!==void 0&&(x.setKeyframes(y),m=getComputedStyle(x.target,x.pseudoElement),m.width!==v||m.height!==f)&&(m=y[0],m.width=v,m.height=f,m=y[y.length-1],m.width=v,m.height=f,x.setKeyframes(y))}}r()},function(c){u.__reactViewTransition===d&&(u.__reactViewTransition=null);try{typeof c=="object"&&c!==null&&c.name==="InvalidStateError"&&(c.message==="View transition was skipped because document visibility state is hidden."||c.message==="Skipping view transition because document visibility state has become hidden."||c.message==="Skipping view transition because viewport size changed."||c.message==="Transition was aborted because of invalid state")&&(c=null),c!==null&&s(c)}finally{o(),l(),r()}}),d.finished.finally(function(){for(var c=0;c<p.length;c++)p[c].cancel();u.__reactViewTransition===d&&(u.__reactViewTransition=null),n()}),d}catch{return o(),l(),r(),null}}function ko(e,t){this._scope=document.documentElement,this._selector="::view-transition-"+e+"("+t+")"}ko.prototype.animate=function(e,t){return t=typeof t=="number"?{duration:t}:ce({},t),t.pseudoElement=this._selector,this._scope.animate(e,t)};ko.prototype.getAnimations=function(){for(var e=this._scope,t=this._selector,a=e.getAnimations({subtree:!0}),o=[],l=0;l<a.length;l++){var i=a[l].effect;i!==null&&i.target===e&&i.pseudoElement===t&&o.push(a[l])}return o};ko.prototype.getComputedStyle=function(){return getComputedStyle(this._scope,this._selector)};function X1(e){return{name:e,group:new ko("group",e),imagePair:new ko("image-pair",e),old:new ko("old",e),new:new ko("new",e)}}function Jt(e){this._fragmentFiber=e,this._observers=this._eventListeners=null}Jt.prototype.addEventListener=function(e,t,a){var o=null,l=null;if(!(a!=null&&typeof a!="boolean"&&(o=a.signal||null,o!==null&&o.aborted))){this._eventListeners===null&&(this._eventListeners=[]);var i=this._eventListeners;if(L1(i,e,t,a)===-1){var r=this,n=t;a!=null&&typeof a!="boolean"&&a.once===!0&&(n=function(s){r.removeEventListener(e,t,a),typeof t=="function"?t.call(this,s):t.handleEvent(s)}),o!==null&&(l=r.removeEventListener.bind(r,e,t,a),o.addEventListener("abort",l,{once:!0}),l=o.removeEventListener.bind(o,"abort",l)),o=ii(a),i.push({type:e,listener:t,optionsOrUseCapture:a,attachedListener:n,cleanup:l}),Ft(this._fragmentFiber.child,!1,pb,e,n,o)}this._eventListeners=i}};function pb(e,t,a,o){return tt(e).addEventListener(t,a,o),!1}Jt.prototype.removeEventListener=function(e,t,a){var o=this._eventListeners;if(o!==null&&(t=L1(o,e,t,a),t!==-1)){var l=o[t];a=l.attachedListener;var i=l.cleanup;l=ii(l.optionsOrUseCapture),Ft(this._fragmentFiber.child,!1,gb,e,a,l),o.splice(t,1),i!==null&&i()}};function gb(e,t,a,o){return tt(e).removeEventListener(t,a,o),!1}function ii(e){return e!=null&&typeof e!="boolean"&&(e.once===!0||e.signal instanceof AbortSignal)?{capture:e.capture,passive:e.passive}:e}function jg(e){return e==null?"c=0":typeof e=="boolean"?"c="+(e?"1":"0"):"c="+(e.capture?"1":"0")}function L1(e,t,a,o){if(e.length===0)return-1;o=jg(o);for(var l=0;l<e.length;l++){var i=e[l];if(i.type===t&&i.listener===a&&jg(i.optionsOrUseCapture)===o)return l}return-1}Jt.prototype.dispatchEvent=function(e){var t=tl(this._fragmentFiber);if(t===null)return!0;t=tt(t);var a=this._eventListeners;if(a!==null&&0<a.length||!e.bubbles){var o=t.nodeType===9?t.createComment(""):document.createTextNode("");if(a)for(var l=0;l<a.length;l++){var i=a[l];o.addEventListener(i.type,i.attachedListener,ii(i.optionsOrUseCapture))}if(t.appendChild(o),e=o.dispatchEvent(e),a)for(l=0;l<a.length;l++)i=a[l],o.removeEventListener(i.type,i.attachedListener,ii(i.optionsOrUseCapture));return t.removeChild(o),e}return t.dispatchEvent(e)};Jt.prototype.focus=function(e){Ft(this._fragmentFiber.child,!0,I1,e,void 0,void 0)};function I1(e,t){return e.tag===6?!1:(e=tt(e),zb(e,t))}Jt.prototype.focusLast=function(e){var t=[];Ft(this._fragmentFiber.child,!0,_m,t,void 0,void 0);for(var a=t.length-1;0<=a&&!I1(t[a],e);a--);};function _m(e,t){return t.push(e),!1}Jt.prototype.blur=function(){var e=tl(this._fragmentFiber);e!==null&&(e=tt(e),e=pr(e).activeElement,e!==null&&Ft(this._fragmentFiber.child,!1,hb,e,void 0,void 0))};function hb(e,t){return e.tag===6?!1:(e=tt(e),e===t||e.contains(t)?(t.blur(),!0):!1)}Jt.prototype.observeUsing=function(e){this._observers===null&&(this._observers=new Set),this._observers.add(e),Ft(this._fragmentFiber.child,!1,vb,e,void 0,void 0)};function vb(e,t){return e.tag===6||(e=tt(e),t.observe(e)),!1}Jt.prototype.unobserveUsing=function(e){var t=this._observers;if(t!==null&&t.has(e)){t.delete(e),Ft(this._fragmentFiber.child,!1,_b,e,void 0,void 0);for(var a=t=0;a<da.length;a++){var o=da[a];o.fragmentInstance===this&&o.observer===e?e.unobserve(o.instance):da[t++]=o}da.length=t}};function _b(e,t){return e.tag===6||(e=tt(e),t.unobserve(e)),!1}var da=[],df=!1;function xb(e,t,a){da.push({fragmentInstance:e,observer:t,instance:a}),df||(df=!0,Ob(function(){df=!1;var o=da;da=[];for(var l=0;l<o.length;l++){var i=o[l];i.observer.unobserve(i.instance)}}))}Jt.prototype.getClientRects=function(){var e=[];return Ft(this._fragmentFiber.child,!1,yb,e,void 0,void 0),e};function yb(e,t){if(e.tag===6){e=e.stateNode;var a=e.ownerDocument.createRange();a.selectNodeContents(e),t.push.apply(t,a.getClientRects())}else e=tt(e),t.push.apply(t,e.getClientRects());return!1}Jt.prototype.getRootNode=function(e){var t=tl(this._fragmentFiber);return t===null?this:tt(t).getRootNode(e)};Jt.prototype.compareDocumentPosition=function(e){var t=tl(this._fragmentFiber);if(t===null)return Node.DOCUMENT_POSITION_DISCONNECTED;var a=[];Ft(this._fragmentFiber.child,!1,_m,a,void 0,void 0);var o=tt(t);if(a.length===0){if(a=o,B0(this._fragmentFiber)){e:{for(t=this._fragmentFiber.return;t!==null;){if(t.tag===4){t=t.stateNode.containerInfo;break e}if(t.tag===3||t.tag===5||t.tag===27)break;t=t.return}t=null}t!=null&&(a=t)}t=this._fragmentFiber;var l=o=a.compareDocumentPosition(e);return a===e?l=Node.DOCUMENT_POSITION_CONTAINS:o&Node.DOCUMENT_POSITION_CONTAINED_BY&&(a=ph(t)[1],a===null?l=Node.DOCUMENT_POSITION_PRECEDING:(e=tt(a).compareDocumentPosition(e),l=e===0||e&Node.DOCUMENT_POSITION_FOLLOWING?Node.DOCUMENT_POSITION_FOLLOWING:Node.DOCUMENT_POSITION_PRECEDING)),l|=Node.DOCUMENT_POSITION_IMPLEMENTATION_SPECIFIC}t=tt(a[0]),l=tt(a[a.length-1]);var i=B0(this._fragmentFiber)?t.parentElement:o;if(i==null)return Node.DOCUMENT_POSITION_DISCONNECTED;o=i.compareDocumentPosition(t)&Node.DOCUMENT_POSITION_CONTAINED_BY,i=i.compareDocumentPosition(l)&Node.DOCUMENT_POSITION_CONTAINED_BY;var r=t.compareDocumentPosition(e),n=l.compareDocumentPosition(e),s=r&Node.DOCUMENT_POSITION_CONTAINED_BY||n&Node.DOCUMENT_POSITION_CONTAINED_BY;return n=o&&i&&r&Node.DOCUMENT_POSITION_FOLLOWING&&n&Node.DOCUMENT_POSITION_PRECEDING,t=o&&t===e||i&&l===e||s||n?Node.DOCUMENT_POSITION_CONTAINED_BY:!o&&t===e||!i&&l===e?Node.DOCUMENT_POSITION_IMPLEMENTATION_SPECIFIC:r,t&Node.DOCUMENT_POSITION_DISCONNECTED||t&Node.DOCUMENT_POSITION_IMPLEMENTATION_SPECIFIC||Sb(t,this._fragmentFiber,a[0],a[a.length-1],e)?t:Node.DOCUMENT_POSITION_IMPLEMENTATION_SPECIFIC};function Sb(e,t,a,o,l){var i=Fo(l);if(e&Node.DOCUMENT_POSITION_CONTAINED_BY){if(a=!!i)e:{for(;i!==null;){if(i.tag===7&&(i===t||i.alternate===t)){a=!0;break e}i=i.return}a=!1}return a}if(e&Node.DOCUMENT_POSITION_CONTAINS){if(i===null)return i=l.ownerDocument,l===i||l===i.documentElement||l===i.body;e:{for(i=t,t=tl(t);i!==null;){if(!(i.tag!==5&&i.tag!==3&&i.tag!==27||i!==t&&i.alternate!==t)){i=!0;break e}i=i.return}i=!1}return i}return e&Node.DOCUMENT_POSITION_PRECEDING?((t=!!i)&&!(t=i===a)&&(t=hf(a,i,z0),t===null?t=!1:(Ft(t,!0,Wx,i,a),i=El,El=null,t=i!==null)),t):e&Node.DOCUMENT_POSITION_FOLLOWING?((t=!!i)&&!(t=i===o)&&(t=hf(o,i,z0),t===null?t=!1:(Ft(t,!0,Jx,i,o),i=El,gf=El=null,t=i!==null)),t):!1}function Kg(e,t){var a=e.ownerDocument.createRange();a.selectNodeContents(e),e=a.getBoundingClientRect(),window.scrollTo(window.scrollX+e.left,t?window.scrollY+e.top:window.scrollY+e.bottom-window.innerHeight)}Jt.prototype.scrollIntoView=function(e){if(typeof e=="object")throw Error(A(566));var t=[];Ft(this._fragmentFiber.child,!1,_m,t,void 0,void 0);var a=e!==!1;if(t.length===0){var o=ph(this._fragmentFiber);if(o=a?o[1]||o[0]||tl(this._fragmentFiber):o[0]||o[1],o===null)return;if(o.tag===6){e=tt(o),Kg(e,a);return}if(o=tt(o),o.nodeType!==9){if(o.nodeType===11){a="host"in o?o.host:null,a!==null&&a.scrollIntoView(e);return}o.scrollIntoView(e)}}for(o=a?t.length-1:0;o!==(a?-1:t.length);){var l=t[o];l.tag===6?(l=tt(l),Kg(l,a)):tt(l).scrollIntoView(e),o+=a?-1:1}};function bb(e,t){return e=tt(e),j1(e,t),!1}function j1(e,t){e.reactFragments==null&&(e.reactFragments=new Set),e.reactFragments.add(t)}function K1(e,t){var a=t._eventListeners;if(a!==null)for(var o=0;o<a.length;o++){var l=a[o];e.addEventListener(l.type,l.attachedListener,ii(l.optionsOrUseCapture))}e.nodeType!==3&&(a=t._observers,a!==null&&a.forEach(function(i){for(var r=0,n=0;n<da.length;n++){var s=da[n];(s.fragmentInstance!==t||s.observer!==i||s.instance!==e)&&(da[r++]=s)}da.length=r,i.observe(e)}),j1(e,t))}function Ab(e,t){var a=t._eventListeners;if(a!==null)for(var o=0;o<a.length;o++){var l=a[o];e.removeEventListener(l.type,l.attachedListener,ii(l.optionsOrUseCapture))}e.nodeType!==3&&(a=t._observers,a!==null&&a.forEach(function(i){typeof i.rootMargin=="string"?xb(t,i,e):i.unobserve(e)}),e.reactFragments!=null&&e.reactFragments.delete(t))}function yc(e){var t=e.firstChild;for(t&&t.nodeType===10&&(t=t.nextSibling);t;){var a=t;switch(t=t.nextSibling,a.nodeName){case"HTML":case"HEAD":case"BODY":yc(a),rs(a);continue;case"SCRIPT":case"STYLE":continue;case"LINK":if(a.rel.toLowerCase()==="stylesheet")continue}e.removeChild(a)}}function Cb(e,t,a,o){for(;e.nodeType===1;){var l=a;if(e.nodeName.toLowerCase()!==t.toLowerCase()){if(!o&&(e.nodeName!=="INPUT"||e.type!=="hidden"))break}else if(o){if(!e[Ar])switch(t){case"meta":if(!e.hasAttribute("itemprop"))break;return e;case"link":if(i=e.getAttribute("rel"),i==="stylesheet"&&e.hasAttribute("data-precedence"))break;if(i!==l.rel||e.getAttribute("href")!==(l.href==null||l.href===""?null:l.href)||e.getAttribute("crossorigin")!==(l.crossOrigin==null?null:l.crossOrigin)||e.getAttribute("title")!==(l.title==null?null:l.title))break;return e;case"style":if(e.hasAttribute("data-precedence"))break;return e;case"script":if(i=e.getAttribute("src"),(i!==(l.src==null?null:l.src)||e.getAttribute("type")!==(l.type==null?null:l.type)||e.getAttribute("crossorigin")!==(l.crossOrigin==null?null:l.crossOrigin))&&i&&e.hasAttribute("async")&&!e.hasAttribute("itemprop"))break;return e;default:return e}}else if(t==="input"&&e.type==="hidden"){var i=l.name==null?null:""+l.name;if(l.type==="hidden"&&e.getAttribute("name")===i)return e}else return e;if(e=sa(e.nextSibling),e===null)break}return null}function wb(e,t,a){if(t==="")return null;for(;e.nodeType!==3;)if((e.nodeType!==1||e.nodeName!=="INPUT"||e.type!=="hidden")&&!a||(e=sa(e.nextSibling),e===null))return null;return e}function Z1(e,t){for(;e.nodeType!==8;)if((e.nodeType!==1||e.nodeName!=="INPUT"||e.type!=="hidden")&&!t||(e=sa(e.nextSibling),e===null))return null;return e}function Sc(e){return e.data==="$?"||e.data==="$~"}function xm(e){return e.data==="$!"||e.data==="$?"&&e.ownerDocument.readyState!=="loading"}function Bb(e,t){var a=e.ownerDocument;if(e.data==="$~")e._reactRetry=t;else if(e.data!=="$?"||a.readyState!=="loading")t();else{var o=function(){t(),a.removeEventListener("DOMContentLoaded",o)};a.addEventListener("DOMContentLoaded",o),e._reactRetry=o}}function sa(e){for(;e!=null;e=e.nextSibling){var t=e.nodeType;if(t===1||t===3)break;if(t===8){if(t=e.data,t==="$"||t==="$!"||t==="$?"||t==="$~"||t==="&"||t==="F!"||t==="F")break;if(t==="/$"||t==="/&")return null}}return e}var bc=null;function Zg(e){e=e.nextSibling;for(var t=0;e;){if(e.nodeType===8){var a=e.data;if(a==="/$"||a==="/&"){if(t===0)return sa(e.nextSibling);t--}else a!=="$"&&a!=="$!"&&a!=="$?"&&a!=="$~"&&a!=="&"||t++}e=e.nextSibling}return null}function Pg(e){e=e.previousSibling;for(var t=0;e;){if(e.nodeType===8){var a=e.data;if(a==="$"||a==="$!"||a==="$?"||a==="$~"||a==="&"){if(t===0)return e;t--}else a!=="/$"&&a!=="/&"||t++}e=e.previousSibling}return null}function zb(e,t){function a(){o=!0}if(e.ownerDocument.activeElement===e)return!0;var o=!1;try{e.ownerDocument.addEventListener("focus",a,!0),(e.focus||HTMLElement.prototype.focus).call(e,t)}finally{e.ownerDocument.removeEventListener("focus",a,!0)}return o}function Ob(e){Xg(function(){Xg(function(t){return e(t)})})}function P1(e,t,a){switch(t=pr(a),e){case"html":if(e=t.documentElement,!e)throw Error(A(452));return e;case"head":if(e=t.head,!e)throw Error(A(453));return e;case"body":if(e=t.body,!e)throw Error(A(454));return e;default:throw Error(A(451))}}function W1(e,t,a){for(var o in a){var l=a[o];a.hasOwnProperty(o)&&l!=null&&ne(e,t,o,null,ob,l)}a.dangerouslySetInnerHTML!=null&&(e.textContent=""),e.onclick===wa&&(e.onclick=null),rs(e)}function pf(e){for(var t=e.attributes;t.length;)e.removeAttributeNode(t[0]);rs(e)}var ua=new Map,Wg=new Set;function gr(e){if(typeof e.getRootNode=="function"){var t=e.getRootNode();if(t.nodeType===9||t.nodeType===11)return t}return e.nodeType===9?e:e.ownerDocument}var Pa=ae.d;ae.d={f:Eb,r:Ub,D:Tb,C:Mb,L:Db,m:Rb,X:Nb,S:Vb,M:Yb};function Eb(){var e=Pa.f(),t=ys();return e||t}function Ub(e){var t=ci(e);t!==null&&t.tag===5&&t.type==="form"?Vv(t):Pa.r(e)}var gi=typeof document>"u"?null:document;function J1(e,t,a){var o=gi;if(o&&typeof t=="string"&&t){var l=ia(t);l='link[rel="'+e+'"][href="'+l+'"]',typeof a=="string"&&(l+='[crossorigin="'+a+'"]'),Wg.has(l)||(Wg.add(l),e={rel:e,crossOrigin:a,href:t},o.querySelector(l)===null&&(t=o.createElement("link"),xt(t,"link",e),ut(t),o.head.appendChild(t)))}}function Tb(e){Pa.D(e),J1("dns-prefetch",e,null)}function Mb(e,t){Pa.C(e,t),J1("preconnect",e,t)}function Db(e,t,a){Pa.L(e,t,a);var o=gi;if(o&&e&&t){var l='link[rel="preload"][as="'+ia(t)+'"]';t==="image"&&a&&a.imageSrcSet?(l+='[imagesrcset="'+ia(a.imageSrcSet)+'"]',typeof a.imageSizes=="string"&&(l+='[imagesizes="'+ia(a.imageSizes)+'"]')):l+='[href="'+ia(e)+'"]';var i=l;switch(t){case"style":i=ri(e);break;case"script":i=hi(e)}if(!(ua.has(i)||(e=ce({rel:"preload",href:t==="image"&&a&&a.imageSrcSet?void 0:e,as:t},a),ua.set(i,e),o.querySelector(l)!==null||t==="style"&&o.querySelector(Er(i))||t==="script"&&o.querySelector(Ur(i))))){var r=o.createElement("link");xt(r,"link",e),t==="style"&&(r[Rn]=!0,r.onload=r.onerror=function(){zh(r)}),ut(r),o.head.appendChild(r)}}}function Rb(e,t){Pa.m(e,t);var a=gi;if(a&&e){var o=t&&typeof t.as=="string"?t.as:"script",l='link[rel="modulepreload"][as="'+ia(o)+'"][href="'+ia(e)+'"]',i=l;switch(o){case"audioworklet":case"paintworklet":case"serviceworker":case"sharedworker":case"worker":case"script":i=hi(e)}if(!ua.has(i)&&(e=ce({rel:"modulepreload",href:e},t),ua.set(i,e),a.querySelector(l)===null)){switch(o){case"audioworklet":case"paintworklet":case"serviceworker":case"sharedworker":case"worker":case"script":if(a.querySelector(Ur(i)))return}o=a.createElement("link"),xt(o,"link",e),ut(o),a.head.appendChild(o)}}}function Vb(e,t,a){Pa.S(e,t,a);var o=gi;if(o&&e){var l=kl(o).hoistableStyles,i=ri(e);t=t||"default";var r=l.get(i);if(!r){var n={loading:0,preload:null};if(r=o.querySelector(Er(i)))n.loading=5;else{e=ce({rel:"stylesheet",href:e,"data-precedence":t},a),(a=ua.get(i))&&ym(e,a);var s=r=o.createElement("link");ut(s),xt(s,"link",e),s._p=new Promise(function(u,d){s.onload=u,s.onerror=d}),s.addEventListener("load",function(){n.loading|=1}),s.addEventListener("error",function(){n.loading|=2}),n.loading|=4,wn(r,t,o)}r={type:"stylesheet",instance:r,count:1,state:n},l.set(i,r)}}}function Nb(e,t){Pa.X(e,t);var a=gi;if(a&&e){var o=kl(a).hoistableScripts,l=hi(e),i=o.get(l);i||(i=a.querySelector(Ur(l)),i||(e=ce({src:e,async:!0},t),(t=ua.get(l))&&Sm(e,t),i=a.createElement("script"),ut(i),xt(i,"link",e),a.head.appendChild(i)),i={type:"script",instance:i,count:1,state:null},o.set(l,i))}}function Yb(e,t){Pa.M(e,t);var a=gi;if(a&&e){var o=kl(a).hoistableScripts,l=hi(e),i=o.get(l);i||(i=a.querySelector(Ur(l)),i||(e=ce({src:e,async:!0,type:"module"},t),(t=ua.get(l))&&Sm(e,t),i=a.createElement("script"),ut(i),xt(i,"link",e),a.head.appendChild(i)),i={type:"script",instance:i,count:1,state:null},o.set(l,i))}}function Jg(e,t,a,o){var l=(l=go.current)?gr(l):null;if(!l)throw Error(A(446));switch(e){case"meta":case"title":return null;case"style":return typeof a.precedence=="string"&&typeof a.href=="string"?(a=ri(a.href),t=kl(l).hoistableStyles,o=t.get(a),o||(o={type:"style",instance:null,count:0,state:null},t.set(a,o)),o):{type:"void",instance:null,count:0,state:null};case"link":if(a.rel==="stylesheet"&&typeof a.href=="string"&&typeof a.precedence=="string"){e=ri(a.href);var i=kl(l).hoistableStyles,r=i.get(e);if(r||(l=l.ownerDocument||l,r={type:"stylesheet",instance:null,count:0,state:{loading:0,preload:null}},i.set(e,r),(i=l.querySelector(Er(e)))?i._p||(r.instance=i,r.state.loading=5):(i=ua.get(e),i||(i={rel:"preload",as:"style",href:a.href,crossOrigin:a.crossOrigin,integrity:a.integrity,media:a.media,hrefLang:a.hrefLang,referrerPolicy:a.referrerPolicy},ua.set(e,i)),Gb(l,e,i,r.state))),t&&o===null)throw Error(A(528,""));return r}if(t&&o!==null)throw Error(A(529,""));return null;case"script":return t=a.async,a=a.src,typeof a=="string"&&t&&typeof t!="function"&&typeof t!="symbol"?(a=hi(a),t=kl(l).hoistableScripts,o=t.get(a),o||(o={type:"script",instance:null,count:0,state:null},t.set(a,o)),o):{type:"void",instance:null,count:0,state:null};default:throw Error(A(444,e))}}function ri(e){return'href="'+ia(e)+'"'}function Er(e){return'link[rel="stylesheet"]['+e+"]"}function $1(e){return ce({},e,{"data-precedence":e.precedence,precedence:null})}function Gb(e,t,a,o){if(t=e.querySelector('link[rel="preload"][as="style"]['+t+"]")){if(t[Rn]!==!0){o.loading=1;return}}else t=e.createElement("link"),t[Rn]=!0,t.onload=t.onerror=zh.bind(null,t),xt(t,"link",a),ut(t),e.head.appendChild(t);o.preload=t,t.addEventListener("load",function(){return o.loading|=1}),t.addEventListener("error",function(){return o.loading|=2})}function hi(e){return'[src="'+ia(e)+'"]'}function Ur(e){return"script[async]"+e}function $g(e,t,a){if(t.count++,t.instance===null)switch(t.type){case"style":var o=e.querySelector('style[data-href~="'+ia(a.href)+'"]');if(o)return t.instance=o,ut(o),o;var l=ce({},a,{"data-href":a.href,"data-precedence":a.precedence,href:null,precedence:null});return o=(e.ownerDocument||e).createElement("style"),ut(o),xt(o,"style",l),wn(o,a.precedence,e),t.instance=o;case"stylesheet":l=ri(a.href);var i=e.querySelector(Er(l));if(i)return t.state.loading|=4,t.instance=i,ut(i),i;o=$1(a),(l=ua.get(l))&&ym(o,l),i=(e.ownerDocument||e).createElement("link"),ut(i);var r=i;return r._p=new Promise(function(n,s){r.onload=n,r.onerror=s}),xt(i,"link",o),t.state.loading|=4,wn(i,a.precedence,e),t.instance=i;case"script":return i=hi(a.src),(l=e.querySelector(Ur(i)))?(t.instance=l,ut(l),l):(o=a,(l=ua.get(i))&&(o=ce({},a),Sm(o,l)),e=e.ownerDocument||e,l=e.createElement("script"),ut(l),xt(l,"link",o),e.head.appendChild(l),t.instance=l);case"void":return null;default:throw Error(A(443,t.type))}else t.type==="stylesheet"&&(t.state.loading&4)===0&&(o=t.instance,t.state.loading|=4,wn(o,a.precedence,e));return t.instance}function wn(e,t,a){for(var o=a.querySelectorAll('link[rel="stylesheet"][data-precedence],style[data-precedence]'),l=o.length?o[o.length-1]:null,i=l,r=0;r<o.length;r++){var n=o[r];if(n.dataset.precedence===t)i=n;else if(i!==l)break}i?i.parentNode.insertBefore(e,i.nextSibling):(t=a.nodeType===9?a.head:a,t.insertBefore(e,t.firstChild))}function ym(e,t){e.crossOrigin==null&&(e.crossOrigin=t.crossOrigin),e.referrerPolicy==null&&(e.referrerPolicy=t.referrerPolicy),e.title==null&&(e.title=t.title)}function Sm(e,t){e.crossOrigin==null&&(e.crossOrigin=t.crossOrigin),e.referrerPolicy==null&&(e.referrerPolicy=t.referrerPolicy),e.integrity==null&&(e.integrity=t.integrity)}var Bn=null;function eh(e,t,a){if(Bn===null){var o=new Map,l=Bn=new Map;l.set(a,o)}else l=Bn,o=l.get(a),o||(o=new Map,l.set(a,o));if(o.has(e))return o;for(o.set(e,null),a=a.getElementsByTagName(e),l=0;l<a.length;l++){var i=a[l];if(!(i[Ar]||i[gt]||e==="link"&&i.getAttribute("rel")==="stylesheet")&&i.namespaceURI!=="http://www.w3.org/2000/svg"){var r=i.getAttribute(t)||"";r=e+r;var n=o.get(r);n?n.push(i):o.set(r,[i])}}return o}function Ac(e,t,a){e=e.ownerDocument||e,e.head.insertBefore(a,t==="title"?e.querySelector("head > title"):null)}function Hb(e,t,a){if(a===1||t.itemProp!=null)return!1;switch(e){case"meta":case"title":return!0;case"style":if(typeof t.precedence!="string"||typeof t.href!="string"||t.href==="")break;return!0;case"link":if(typeof t.rel!="string"||typeof t.href!="string"||t.href===""||t.onLoad||t.onError)break;return t.rel==="stylesheet"?(e=t.disabled,typeof t.precedence=="string"&&e==null):!0;case"script":if(t.async&&typeof t.async!="function"&&typeof t.async!="symbol"&&!t.onLoad&&!t.onError&&t.src&&typeof t.src=="string")return!0}return!1}function th(e,t){return e==="img"&&t.src!=null&&t.src!==""&&t.onLoad==null&&t.loading!=="lazy"}function e2(e){return!(e.type==="stylesheet"&&(e.state.loading&3)===0)}function t2(e){return(e.width||100)*(e.height||100)*(typeof devicePixelRatio=="number"?devicePixelRatio:1)*.25}function ah(e,t){typeof t.decode=="function"&&(e.imgCount++,t.complete||(e.imgBytes+=t2(t),e.suspenseyImages.push(t)),e=Qb.bind(e),t.decode().then(e,e))}function Fb(e,t,a,o){if(a.type==="stylesheet"&&(typeof o.media!="string"||matchMedia(o.media).matches!==!1)&&(a.state.loading&4)===0){if(a.instance===null){var l=ri(o.href),i=t.querySelector(Er(l));if(i){t=i._p,t!==null&&typeof t=="object"&&typeof t.then=="function"&&(e.count++,e=hr.bind(e),t.then(e,e)),a.state.loading|=4,a.instance=i,ut(i);return}i=t.ownerDocument||t,o=$1(o),(l=ua.get(l))&&ym(o,l),i=i.createElement("link"),ut(i);var r=i;r._p=new Promise(function(n,s){r.onload=n,r.onerror=s}),xt(i,"link",o),a.instance=i}e.stylesheets===null&&(e.stylesheets=new Map),e.stylesheets.set(a,t),(t=a.state.preload)&&(a.state.loading&3)===0&&(e.count++,a=hr.bind(e),t.addEventListener("load",a),t.addEventListener("error",a))}}var zn=0;function kb(e,t){return e.stylesheets&&e.count===0&&On(e,e.stylesheets),0<e.count||0<e.imgCount?function(a){var o=setTimeout(function(){if(e.stylesheets&&On(e,e.stylesheets),e.unsuspend){var i=e.unsuspend;e.unsuspend=null,i()}},6e4+t);0<e.imgBytes&&zn===0&&(zn=62500*ib());var l=setTimeout(function(){if(e.waitingForImages=!1,e.count===0&&(e.stylesheets&&On(e,e.stylesheets),e.unsuspend)){var i=e.unsuspend;e.unsuspend=null,i()}},(e.imgBytes>zn?50:800)+t);return e.unsuspend=a,function(){e.unsuspend=null,clearTimeout(o),clearTimeout(l)}}:null}function a2(e){if(e.count===0&&(e.imgCount===0||!e.waitingForImages)){if(e.stylesheets)On(e,e.stylesheets);else if(e.unsuspend){var t=e.unsuspend;e.unsuspend=null,t()}}}function hr(){this.count--,a2(this)}function Qb(){this.imgCount--,a2(this)}var os=null;function On(e,t){e.stylesheets=null,e.unsuspend!==null&&(e.count++,os=new Map,t.forEach(qb,e),os=null,hr.call(e))}function qb(e,t){if(!(t.state.loading&4)){var a=os.get(e);if(a)var o=a.get(null);else{a=new Map,os.set(e,a);for(var l=e.querySelectorAll("link[data-precedence],style[data-precedence]"),i=0;i<l.length;i++){var r=l[i];(r.nodeName==="LINK"||r.getAttribute("media")!=="not all")&&(a.set(r.dataset.precedence,r),o=r)}o&&a.set(null,o)}l=t.instance,r=l.getAttribute("data-precedence"),i=a.get(r)||o,i===o&&a.set(null,l),a.set(r,l),this.count++,o=hr.bind(this),l.addEventListener("load",o),l.addEventListener("error",o),i?i.parentNode.insertBefore(l,i.nextSibling):(e=e.nodeType===9?e.head:e,e.insertBefore(l,e.firstChild)),t.state.loading|=4}}var ni={$$typeof:Ca,Provider:null,Consumer:null,_currentValue:Qo,_currentValue2:Qo,_threadCount:0};function Xb(e,t,a,o,l,i,r,n,s){this.tag=1,this.containerInfo=e,this.pingCache=this.current=this.pendingChildren=null,this.timeoutHandle=-1,this.callbackNode=this.next=this.pendingContext=this.context=this.cancelPendingCommit=null,this.callbackPriority=0,this.expirationTimes=ku(-1),this.entangledLanes=this.shellSuspendCounter=this.errorRecoveryDisabledLanes=this.expiredLanes=this.warmLanes=this.pingedLanes=this.suspendedLanes=this.pendingLanes=0,this.entanglements=ku(0),this.hiddenUpdates=ku(null),this.identifierPrefix=o,this.onUncaughtError=l,this.onCaughtError=i,this.onRecoverableError=r,this.pooledCache=null,this.pooledCacheLanes=0,this.formState=s,this.transitionTypes=null,this.incompleteTransitions=new Map}function o2(e,t,a,o,l,i,r,n,s,u,d,p){return e=new Xb(e,t,a,r,s,u,d,p,n),t=1,i===!0&&(t|=24),i=Gt(3,null,null,t),e.current=i,i.stateNode=e,t=kc(),t.refCount++,e.pooledCache=t,t.refCount++,i.memoizedState={element:o,isDehydrated:a,cache:t},Xc(i),e}function l2(e){return e?(e=Yl,e):Yl}function i2(e,t,a,o,l,i){l=l2(l),o.context===null?o.context=l:o.pendingContext=l,o=vo(t),o.payload={element:a},i=i===void 0?null:i,i!==null&&(o.callback=i),a=_o(e,o,t),a!==null&&(Ht(a,e,t),Ki(a,e,t))}function oh(e,t){if(e=e.memoizedState,e!==null&&e.dehydrated!==null){var a=e.retryLane;e.retryLane=a!==0&&a<t?a:t}}function bm(e,t){oh(e,t),(e=e.alternate)&&oh(e,t)}function r2(e){if(e.tag===13||e.tag===31){var t=ll(e,67108864);t!==null&&Ht(t,e,67108864),bm(e,67108864)}}function lh(e){if(e.tag===13||e.tag===31){var t=Pt();t=Ec(t);var a=ll(e,t);a!==null&&Ht(a,e,t),bm(e,t)}}var si=!0;function Lb(e,t,a,o){var l=N.T;N.T=null;var i=ae.p;try{ae.p=2,Am(e,t,a,o)}finally{ae.p=i,N.T=l}}function Ib(e,t,a,o){var l=N.T;N.T=null;var i=ae.p;try{ae.p=8,Am(e,t,a,o)}finally{ae.p=i,N.T=l}}function Am(e,t,a,o){if(si){var l=Cc(o);if(l===null)cf(e,t,o,ls,a),ih(e,o);else if(Kb(l,e,t,a,o))o.stopPropagation();else if(ih(e,o),t&4&&-1<jb.indexOf(e)){for(;l!==null;){var i=ci(l);if(i!==null)switch(i.tag){case 3:if(i=i.stateNode,i.current.memoizedState.isDehydrated){var r=Yo(i.pendingLanes);if(r!==0){var n=i;for(n.pendingLanes|=2,n.entangledLanes|=2;r;){var s=1<<31-Zt(r);n.entanglements[1]|=s,r&=~s}Ma(i),(te&6)===0&&(Jn=jt()+500,Or(0,!1))}}break;case 31:case 13:n=ll(i,2),n!==null&&Ht(n,i,2),ys(),bm(i,2)}if(i=Cc(o),i===null&&cf(e,t,o,ls,a),i===l)break;l=i}l!==null&&o.stopPropagation()}else cf(e,t,o,null,a)}}function Cc(e){return e=Mc(e),Cm(e)}var ls=null;function Cm(e){if(ls=null,e=Fo(e),e!==null){var t=xr(e);if(t===null)e=null;else{var a=t.tag;if(a===13){if(e=ch(t),e!==null)return e;e=null}else if(a===31){if(e=mh(t),e!==null)return e;e=null}else if(a===3){if(t.stateNode.current.memoizedState.isDehydrated)return t.tag===3?t.stateNode.containerInfo:null;e=null}else t!==e&&(e=null)}}return ls=e,null}function n2(e){switch(e){case"beforetoggle":case"cancel":case"click":case"close":case"contextmenu":case"copy":case"cut":case"auxclick":case"dblclick":case"dragend":case"dragstart":case"drop":case"focusin":case"focusout":case"input":case"invalid":case"keydown":case"keypress":case"keyup":case"mousedown":case"mouseup":case"paste":case"pause":case"play":case"pointercancel":case"pointerdown":case"pointerup":case"ratechange":case"reset":case"seeked":case"submit":case"toggle":case"touchcancel":case"touchend":case"touchstart":case"volumechange":case"change":case"selectionchange":case"textInput":case"compositionstart":case"compositionend":case"compositionupdate":case"beforeblur":case"afterblur":case"beforeinput":case"blur":case"fullscreenchange":case"fullscreenerror":case"focus":case"hashchange":case"popstate":case"select":case"selectstart":return 2;case"drag":case"dragenter":case"dragexit":case"dragleave":case"dragover":case"mousemove":case"mouseout":case"mouseover":case"pointermove":case"pointerout":case"pointerover":case"resize":case"scroll":case"touchmove":case"wheel":case"mouseenter":case"mouseleave":case"pointerenter":case"pointerleave":return 8;case"message":switch(ny()){case _h:return 2;case xh:return 8;case Dn:case sy:return 32;case yh:return 268435456;default:return 32}default:return 32}}var wc=!1,bo=null,Ao=null,Co=null,vr=new Map,_r=new Map,no=[],jb="mousedown mouseup touchcancel touchend touchstart auxclick dblclick pointercancel pointerdown pointerup dragend dragstart drop compositionend compositionstart keydown keypress keyup input textInput copy cut paste click change contextmenu reset".split(" ");function ih(e,t){switch(e){case"focusin":case"focusout":bo=null;break;case"dragenter":case"dragleave":Ao=null;break;case"mouseover":case"mouseout":Co=null;break;case"pointerover":case"pointerout":vr.delete(t.pointerId);break;case"gotpointercapture":case"lostpointercapture":_r.delete(t.pointerId)}}function Yi(e,t,a,o,l,i){return e===null||e.nativeEvent!==i?(e={blockedOn:t,domEventName:a,eventSystemFlags:o,nativeEvent:i,targetContainers:[l]},t!==null&&(t=ci(t),t!==null&&r2(t)),e):(e.eventSystemFlags|=o,t=e.targetContainers,l!==null&&t.indexOf(l)===-1&&t.push(l),e)}function Kb(e,t,a,o,l){switch(t){case"focusin":return bo=Yi(bo,e,t,a,o,l),!0;case"dragenter":return Ao=Yi(Ao,e,t,a,o,l),!0;case"mouseover":return Co=Yi(Co,e,t,a,o,l),!0;case"pointerover":var i=l.pointerId;return vr.set(i,Yi(vr.get(i)||null,e,t,a,o,l)),!0;case"gotpointercapture":return i=l.pointerId,_r.set(i,Yi(_r.get(i)||null,e,t,a,o,l)),!0}return!1}function s2(e){var t=Fo(e.target);if(t!==null){var a=xr(t);if(a!==null){if(t=a.tag,t===13){if(t=ch(a),t!==null){e.blockedOn=t,T0(e.priority,function(){lh(a)});return}}else if(t===31){if(t=mh(a),t!==null){e.blockedOn=t,T0(e.priority,function(){lh(a)});return}}else if(t===3&&a.stateNode.current.memoizedState.isDehydrated){e.blockedOn=a.tag===3?a.stateNode.containerInfo:null;return}}}e.blockedOn=null}function En(e){if(e.blockedOn!==null)return!1;for(var t=e.targetContainers;0<t.length;){var a=Cc(e.nativeEvent);if(a===null){a=e.nativeEvent;var o=new a.constructor(a.type,a);Of=o,a.target.dispatchEvent(o),Of=null}else return t=ci(a),t!==null&&r2(t),e.blockedOn=a,!1;t.shift()}return!0}function rh(e,t,a){En(e)&&a.delete(t)}function Zb(){wc=!1,bo!==null&&En(bo)&&(bo=null),Ao!==null&&En(Ao)&&(Ao=null),Co!==null&&En(Co)&&(Co=null),vr.forEach(rh),_r.forEach(rh)}function un(e,t){e.blockedOn===t&&(e.blockedOn=null,wc||(wc=!0,at.unstable_scheduleCallback(at.unstable_NormalPriority,Zb)))}var fn=null;function nh(e){fn!==e&&(fn=e,at.unstable_scheduleCallback(at.unstable_NormalPriority,function(){fn===e&&(fn=null);for(var t=0;t<e.length;t+=3){var a=e[t],o=e[t+1],l=e[t+2];if(typeof o!="function"){if(Cm(o||a)===null)continue;break}var i=ci(a);i!==null&&(e.splice(t,3),t-=3,Xf(i,{pending:!0,data:l,method:a.method,action:o},o,l))}}))}function ui(e){function t(s){return un(s,e)}bo!==null&&un(bo,e),Ao!==null&&un(Ao,e),Co!==null&&un(Co,e),vr.forEach(t),_r.forEach(t);for(var a=0;a<no.length;a++){var o=no[a];o.blockedOn===e&&(o.blockedOn=null)}for(;0<no.length&&(a=no[0],a.blockedOn===null);)s2(a),a.blockedOn===null&&no.shift();if(a=(e.ownerDocument||e).$$reactFormReplay,a!=null)for(o=0;o<a.length;o+=3){var l=a[o],i=a[o+1],r=l[kt]||null;if(typeof i=="function")r||nh(a);else if(r){var n=null;if(i&&i.hasAttribute("formAction")){if(l=i,r=i[kt]||null)n=r.formAction;else if(Cm(l)!==null)continue}else n=r.action;typeof n=="function"?a[o+1]=n:(a.splice(o,3),o-=3),nh(a)}}}function u2(){function e(i){i.canIntercept&&i.info==="react-transition"&&i.intercept({handler:function(){return new Promise(function(r){return l=r})},focusReset:"manual",scroll:"manual"})}function t(){l!==null&&(l(),l=null),o||setTimeout(a,20)}function a(){if(!o&&!navigation.transition){var i=navigation.currentEntry;i&&i.url!=null&&navigation.navigate(i.url,{state:i.getState(),info:"react-transition",history:"replace"})}}if(typeof navigation=="object"){var o=!1,l=null;return navigation.addEventListener("navigate",e),navigation.addEventListener("navigatesuccess",t),navigation.addEventListener("navigateerror",t),setTimeout(a,100),function(){o=!0,navigation.removeEventListener("navigate",e),navigation.removeEventListener("navigatesuccess",t),navigation.removeEventListener("navigateerror",t),l!==null&&(l(),l=null)}}}function wm(e){this._internalRoot=e}As.prototype.render=wm.prototype.render=function(e){var t=this._internalRoot;if(t===null)throw Error(A(409));var a=t.current,o=Pt();i2(a,o,e,t,null,null)};As.prototype.unmount=wm.prototype.unmount=function(){var e=this._internalRoot;if(e!==null){this._internalRoot=null;var t=e.containerInfo;i2(e.current,2,null,e,null,null),ys(),t[fi]=null}};function As(e){this._internalRoot=e}As.prototype.unstable_scheduleHydration=function(e){if(e){var t=Bh();e={blockedOn:null,target:e,priority:t};for(var a=0;a<no.length&&t!==0&&t<no[a].priority;a++);no.splice(a,0,e),a===0&&s2(e)}};var sh=uh.version;if(sh!=="19.3.1")throw Error(A(527,sh,"19.3.1"));ae.findDOMNode=function(e){var t=e._reactInternals;if(t===void 0)throw typeof e.render=="function"?Error(A(188)):(e=Object.keys(e).join(","),Error(A(268,e)));return e=Px(t),e=e!==null?dh(e):null,e=e===null?null:e.stateNode,e};var Pb={bundleType:0,version:"19.3.1",rendererPackageName:"react-dom",currentDispatcherRef:N,reconcilerVersion:"19.3.1"};if(typeof __REACT_DEVTOOLS_GLOBAL_HOOK__<"u"&&(Gi=__REACT_DEVTOOLS_GLOBAL_HOOK__,!Gi.isDisabled&&Gi.supportsFiber))try{yr=Gi.inject(Pb),Kt=Gi}catch{}var Gi;Cs.createRoot=function(e,t){if(!fh(e))throw Error(A(299));var a=!1,o="",l=qv,i=Xv,r=Lv;return t!=null&&(t.unstable_strictMode===!0&&(a=!0),t.identifierPrefix!==void 0&&(o=t.identifierPrefix),t.onUncaughtError!==void 0&&(l=t.onUncaughtError),t.onCaughtError!==void 0&&(i=t.onCaughtError),t.onRecoverableError!==void 0&&(r=t.onRecoverableError)),t=o2(e,1,!1,null,null,a,o,null,l,i,r,u2),e[fi]=t.current,hm(e),new wm(t)};Cs.hydrateRoot=function(e,t,a){if(!fh(e))throw Error(A(299));var o=!1,l="",i=qv,r=Xv,n=Lv,s=null;return a!=null&&(a.unstable_strictMode===!0&&(o=!0),a.identifierPrefix!==void 0&&(l=a.identifierPrefix),a.onUncaughtError!==void 0&&(i=a.onUncaughtError),a.onCaughtError!==void 0&&(r=a.onCaughtError),a.onRecoverableError!==void 0&&(n=a.onRecoverableError),a.formState!==void 0&&(s=a.formState)),t=o2(e,1,!0,t,a??null,o,l,s,i,r,n,u2),t.context=l2(null),a=t.current,o=Pt(),o=Ec(o),l=vo(o),l.callback=null,_o(a,l,o),a=o,t.current.lanes=a,br(t,a),Ma(t),e[fi]=t.current,hm(e),new As(t)};Cs.version="19.3.1"});var d2=ha((sw,m2)=>{"use strict";function c2(){if(!(typeof __REACT_DEVTOOLS_GLOBAL_HOOK__>"u"||typeof __REACT_DEVTOOLS_GLOBAL_HOOK__.checkDCE!="function"))try{__REACT_DEVTOOLS_GLOBAL_HOOK__.checkDCE(c2)}catch(e){console.error(e)}}c2(),m2.exports=f2()});var Ou={};S2(Ou,{ColorPanels:()=>pp,Dithering:()=>ap,DotGrid:()=>hd,DotOrbit:()=>md,FlutedGlass:()=>Up,GemSmoke:()=>r0,GodRays:()=>Xd,GrainGradient:()=>rp,HalftoneCmyk:()=>o0,HalftoneDots:()=>$p,Heatmap:()=>Ip,ImageDithering:()=>Gp,LensDistortion:()=>Qp,LiquidMetal:()=>Zp,MeshGradient:()=>ed,Metaballs:()=>Cd,NeuroNoise:()=>sd,PaperTexture:()=>Bp,PerlinNoise:()=>Md,PulsingBorder:()=>fp,ShaderMount:()=>U,SimplexNoise:()=>yd,SmokeRing:()=>ld,Spiral:()=>Kd,StaticMeshGradient:()=>_p,StaticRadialGradient:()=>bp,Swirl:()=>Jd,Voronoi:()=>Nd,Warp:()=>Fd,Water:()=>Rp,Waves:()=>Od,colorPanelsMeta:()=>pl,colorPanelsPresets:()=>dp,ditheringPresets:()=>tp,dotGridPresets:()=>gd,dotOrbitMeta:()=>xi,dotOrbitPresets:()=>cd,flutedGlassPresets:()=>Ep,gemSmokePresets:()=>i0,getShaderColorFromString:()=>B,godRaysMeta:()=>Ai,godRaysPresets:()=>qd,grainGradientMeta:()=>Bi,grainGradientPresets:()=>ip,halftoneCmykPresets:()=>a0,halftoneDotsPresets:()=>Jp,heatmapMeta:()=>Oi,heatmapPresets:()=>Lp,imageDitheringPresets:()=>Yp,isPaperShaderElement:()=>Vs,lensDistortionMeta:()=>Dr,lensDistortionPresets:()=>kp,liquidMetalPresets:()=>Kp,meshGradientMeta:()=>_i,meshGradientPresets:()=>$m,metaballsMeta:()=>ml,metaballsPresets:()=>Ad,neuroNoisePresets:()=>nd,paperTextureMeta:()=>gl,paperTexturePresets:()=>wp,perlinNoisePresets:()=>Td,pulsingBorderMeta:()=>dl,pulsingBorderPresets:()=>up,simplexNoiseMeta:()=>yi,simplexNoisePresets:()=>xd,smokeRingMeta:()=>cl,smokeRingPresets:()=>od,spiralPresets:()=>jd,staticMeshGradientMeta:()=>Mo,staticMeshGradientPresets:()=>vp,staticRadialGradientMeta:()=>zi,staticRadialGradientPresets:()=>Sp,swirlMeta:()=>Ci,swirlPresets:()=>Wd,voronoiMeta:()=>Si,voronoiPresets:()=>Vd,warpMeta:()=>bi,warpPresets:()=>Hd,waterPresets:()=>Dp,wavesPresets:()=>zd});var Ot=E(I(),1);var Fm=`#version 300 es
precision mediump float;

layout(location = 0) in vec4 a_position;

uniform vec2 u_resolution;
uniform float u_pixelRatio;
uniform float u_imageAspectRatio;
uniform float u_originX;
uniform float u_originY;
uniform float u_worldWidth;
uniform float u_worldHeight;
uniform float u_fit;
uniform float u_scale;
uniform float u_rotation;
uniform float u_offsetX;
uniform float u_offsetY;

out vec2 v_objectUV;
out vec2 v_objectBoxSize;
out vec2 v_responsiveUV;
out vec2 v_responsiveBoxGivenSize;
out vec2 v_patternUV;
out vec2 v_patternBoxSize;
out vec2 v_imageUV;

vec3 getBoxSize(float boxRatio, vec2 givenBoxSize) {
  vec2 box = vec2(0.);
  // fit = none
  box.x = boxRatio * min(givenBoxSize.x / boxRatio, givenBoxSize.y);
  float noFitBoxWidth = box.x;
  if (u_fit == 1.) { // fit = contain
    box.x = boxRatio * min(u_resolution.x / boxRatio, u_resolution.y);
  } else if (u_fit == 2.) { // fit = cover
    box.x = boxRatio * max(u_resolution.x / boxRatio, u_resolution.y);
  }
  box.y = box.x / boxRatio;
  return vec3(box, noFitBoxWidth);
}

void main() {
  gl_Position = a_position;

  vec2 uv = gl_Position.xy * .5;
  vec2 boxOrigin = vec2(.5 - u_originX, u_originY - .5);
  vec2 givenBoxSize = vec2(u_worldWidth, u_worldHeight);
  givenBoxSize = max(givenBoxSize, vec2(1.)) * u_pixelRatio;
  float r = u_rotation * 3.14159265358979323846 / 180.;
  mat2 graphicRotation = mat2(cos(r), sin(r), -sin(r), cos(r));
  vec2 graphicOffset = vec2(-u_offsetX, u_offsetY);


  // ===================================================

  float fixedRatio = 1.;
  vec2 fixedRatioBoxGivenSize = vec2(
  (u_worldWidth == 0.) ? u_resolution.x : givenBoxSize.x,
  (u_worldHeight == 0.) ? u_resolution.y : givenBoxSize.y
  );

  v_objectBoxSize = getBoxSize(fixedRatio, fixedRatioBoxGivenSize).xy;
  vec2 objectWorldScale = u_resolution.xy / v_objectBoxSize;

  v_objectUV = uv;
  v_objectUV *= objectWorldScale;
  v_objectUV += boxOrigin * (objectWorldScale - 1.);
  v_objectUV += graphicOffset;
  v_objectUV /= u_scale;
  v_objectUV = graphicRotation * v_objectUV;

  // ===================================================

  v_responsiveBoxGivenSize = vec2(
  (u_worldWidth == 0.) ? u_resolution.x : givenBoxSize.x,
  (u_worldHeight == 0.) ? u_resolution.y : givenBoxSize.y
  );
  float responsiveRatio = v_responsiveBoxGivenSize.x / v_responsiveBoxGivenSize.y;
  vec2 responsiveBoxSize = getBoxSize(responsiveRatio, v_responsiveBoxGivenSize).xy;
  vec2 responsiveBoxScale = u_resolution.xy / responsiveBoxSize;

  #ifdef ADD_HELPERS
  v_responsiveHelperBox = uv;
  v_responsiveHelperBox *= responsiveBoxScale;
  v_responsiveHelperBox += boxOrigin * (responsiveBoxScale - 1.);
  #endif

  v_responsiveUV = uv;
  v_responsiveUV *= responsiveBoxScale;
  v_responsiveUV += boxOrigin * (responsiveBoxScale - 1.);
  v_responsiveUV += graphicOffset;
  v_responsiveUV /= u_scale;
  v_responsiveUV.x *= responsiveRatio;
  v_responsiveUV = graphicRotation * v_responsiveUV;
  v_responsiveUV.x /= responsiveRatio;

  // ===================================================

  float patternBoxRatio = givenBoxSize.x / givenBoxSize.y;
  vec2 patternBoxGivenSize = vec2(
  (u_worldWidth == 0.) ? u_resolution.x : givenBoxSize.x,
  (u_worldHeight == 0.) ? u_resolution.y : givenBoxSize.y
  );
  patternBoxRatio = patternBoxGivenSize.x / patternBoxGivenSize.y;

  vec3 boxSizeData = getBoxSize(patternBoxRatio, patternBoxGivenSize);
  v_patternBoxSize = boxSizeData.xy;
  float patternBoxNoFitBoxWidth = boxSizeData.z;
  vec2 patternBoxScale = u_resolution.xy / v_patternBoxSize;

  v_patternUV = uv;
  v_patternUV += graphicOffset / patternBoxScale;
  v_patternUV += boxOrigin;
  v_patternUV -= boxOrigin / patternBoxScale;
  v_patternUV *= u_resolution.xy;
  v_patternUV /= u_pixelRatio;
  if (u_fit > 0.) {
    v_patternUV *= (patternBoxNoFitBoxWidth / v_patternBoxSize.x);
  }
  v_patternUV /= u_scale;
  v_patternUV = graphicRotation * v_patternUV;
  v_patternUV += boxOrigin / patternBoxScale;
  v_patternUV -= boxOrigin;
  // x100 is a default multiplier between vertex and fragmant shaders
  // we use it to avoid UV presision issues
  v_patternUV *= .01;

  // ===================================================

  vec2 imageBoxSize;
  if (u_fit == 1.) { // contain
    imageBoxSize.x = min(u_resolution.x / u_imageAspectRatio, u_resolution.y) * u_imageAspectRatio;
  } else if (u_fit == 2.) { // cover
    imageBoxSize.x = max(u_resolution.x / u_imageAspectRatio, u_resolution.y) * u_imageAspectRatio;
  } else {
    imageBoxSize.x = min(10.0, 10.0 / u_imageAspectRatio * u_imageAspectRatio);
  }
  imageBoxSize.y = imageBoxSize.x / u_imageAspectRatio;
  vec2 imageBoxScale = u_resolution.xy / imageBoxSize;

  v_imageUV = uv;
  v_imageUV *= imageBoxScale;
  v_imageUV += boxOrigin * (imageBoxScale - 1.);
  v_imageUV += graphicOffset;
  v_imageUV /= u_scale;
  v_imageUV.x *= u_imageAspectRatio;
  v_imageUV = graphicRotation * v_imageUV;
  v_imageUV.x /= u_imageAspectRatio;

  v_imageUV += .5;
  v_imageUV.y = 1. - v_imageUV.y;
}`;var km=1920*1080*4,vi=class{parentElement;canvasElement;gl;program=null;uniformLocations={};fragmentShader;rafId=null;lastRenderTime=0;currentFrame=0;speed=0;currentSpeed=0;providedUniforms;mipmaps=[];hasBeenDisposed=!1;resolutionChanged=!0;textures=new Map;minPixelRatio;maxPixelCount;isSafari=Q2();uniformCache={};textureUnitMap=new Map;ownerDocument;constructor(t,a,o,l,i=0,r=0,n=2,s=km,u=[]){if(t?.nodeType===1)this.parentElement=t;else throw new Error("Paper Shaders: parent element must be an HTMLElement");if(this.ownerDocument=t.ownerDocument,!this.ownerDocument.querySelector("style[data-paper-shader]")){let c=this.ownerDocument.createElement("style");c.innerHTML=k2,c.setAttribute("data-paper-shader",""),this.ownerDocument.head.prepend(c)}let d=this.ownerDocument.createElement("canvas");this.canvasElement=d,this.parentElement.prepend(d),this.fragmentShader=a,this.providedUniforms=o,this.mipmaps=u,this.currentFrame=r,this.minPixelRatio=n,this.maxPixelCount=s;let p=d.getContext("webgl2",{antialias:!1,depth:!1,stencil:!1,...l});if(!p)throw new Error("Paper Shaders: WebGL is not supported in this browser");this.gl=p,this.gl.pixelStorei(this.gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL,!0),this.initProgram(),this.setupPositionAttribute(),this.setupUniforms(),this.setUniformValues(this.providedUniforms),this.setupResizeObserver(),visualViewport?.addEventListener("resize",this.handleVisualViewportChange),this.setupIntersectionObserver(),this.setSpeed(i),this.parentElement.setAttribute("data-paper-shader",""),this.parentElement.paperShaderMount=this,this.ownerDocument.addEventListener("visibilitychange",this.handleDocumentVisibilityChange)}initProgram=()=>{let t=F2(this.gl,Fm,this.fragmentShader);t&&(this.program=t,this.gl.useProgram(t))};setupPositionAttribute=()=>{let t=this.gl.getAttribLocation(this.program,"a_position"),a=this.gl.createBuffer();this.gl.bindBuffer(this.gl.ARRAY_BUFFER,a);let o=[-1,-1,1,-1,-1,1,-1,1,1,-1,1,1];this.gl.bufferData(this.gl.ARRAY_BUFFER,new Float32Array(o),this.gl.STATIC_DRAW),this.gl.enableVertexAttribArray(t),this.gl.vertexAttribPointer(t,2,this.gl.FLOAT,!1,0,0)};setupUniforms=()=>{let t={u_time:this.gl.getUniformLocation(this.program,"u_time"),u_pixelRatio:this.gl.getUniformLocation(this.program,"u_pixelRatio"),u_resolution:this.gl.getUniformLocation(this.program,"u_resolution")};Object.entries(this.providedUniforms).forEach(([a,o])=>{if(t[a]=this.gl.getUniformLocation(this.program,a),o instanceof HTMLImageElement){let l=`${a}AspectRatio`;t[l]=this.gl.getUniformLocation(this.program,l)}}),this.uniformLocations=t};renderScale=1;parentWidth=0;parentHeight=0;parentDevicePixelWidth=0;parentDevicePixelHeight=0;devicePixelsSupported=!1;intersectionObserver=null;isInViewport=!0;resizeObserver=null;setupResizeObserver=()=>{this.resizeObserver=new ResizeObserver(([t])=>{if(t?.borderBoxSize[0]){let a=t.devicePixelContentBoxSize?.[0];a!==void 0&&(this.devicePixelsSupported=!0,this.parentDevicePixelWidth=a.inlineSize,this.parentDevicePixelHeight=a.blockSize),this.parentWidth=t.borderBoxSize[0].inlineSize,this.parentHeight=t.borderBoxSize[0].blockSize}this.handleResize()}),this.resizeObserver.observe(this.canvasElement)};setupIntersectionObserver=()=>{let t=this.ownerDocument.defaultView;t?.IntersectionObserver&&(this.intersectionObserver=new t.IntersectionObserver(([a])=>{this.isInViewport=a?.isIntersecting??!0,this.updateCurrentSpeed()}),this.intersectionObserver.observe(this.parentElement))};handleVisualViewportChange=()=>{this.resizeObserver?.disconnect(),this.setupResizeObserver()};handleResize=()=>{let t=0,a=0,o=Math.max(1,window.devicePixelRatio),l=visualViewport?.scale??1;if(this.devicePixelsSupported){let d=Math.max(1,this.minPixelRatio/o);t=this.parentDevicePixelWidth*d*l,a=this.parentDevicePixelHeight*d*l}else{let d=Math.max(o,this.minPixelRatio)*l;if(this.isSafari){let p=q2(this.ownerDocument);d*=Math.max(1,p)}t=Math.round(this.parentWidth)*d,a=Math.round(this.parentHeight)*d}let i=Math.sqrt(this.maxPixelCount)/Math.sqrt(t*a),r=Math.min(1,i),n=Math.round(t*r),s=Math.round(a*r),u=n/Math.round(this.parentWidth);(this.canvasElement.width!==n||this.canvasElement.height!==s||this.renderScale!==u)&&(this.renderScale=u,this.canvasElement.width=n,this.canvasElement.height=s,this.resolutionChanged=!0,this.gl.viewport(0,0,this.gl.canvas.width,this.gl.canvas.height),this.render(performance.now()))};render=t=>{if(this.hasBeenDisposed)return;if(this.program===null){console.warn("Tried to render before program or gl was initialized");return}let a=t-this.lastRenderTime;this.lastRenderTime=t,this.currentSpeed!==0&&(this.currentFrame+=a*this.currentSpeed),this.gl.clear(this.gl.COLOR_BUFFER_BIT),this.gl.uniform1f(this.uniformLocations.u_time,this.currentFrame*.001),this.resolutionChanged&&(this.gl.uniform2f(this.uniformLocations.u_resolution,this.gl.canvas.width,this.gl.canvas.height),this.gl.uniform1f(this.uniformLocations.u_pixelRatio,this.renderScale),this.resolutionChanged=!1),this.gl.drawArrays(this.gl.TRIANGLES,0,6),this.currentSpeed!==0?this.requestRender():this.rafId=null};requestRender=()=>{this.rafId!==null&&cancelAnimationFrame(this.rafId),this.rafId=requestAnimationFrame(this.render)};setTextureUniform=(t,a)=>{if(!a.complete||a.naturalWidth===0)throw new Error(`Paper Shaders: image for uniform ${t} must be fully loaded`);let{texture:o,textureUnit:l}=this.createTexture(t);this.gl.texImage2D(this.gl.TEXTURE_2D,0,this.gl.RGBA,this.gl.RGBA,this.gl.UNSIGNED_BYTE,a),this.mipmaps.includes(t)&&(this.gl.generateMipmap(this.gl.TEXTURE_2D),this.gl.texParameteri(this.gl.TEXTURE_2D,this.gl.TEXTURE_MIN_FILTER,this.gl.LINEAR_MIPMAP_LINEAR));let i=this.gl.getError();if(i!==this.gl.NO_ERROR||o===null){console.error("Paper Shaders: WebGL error when uploading texture:",i);return}this.textures.set(t,o);let r=this.uniformLocations[t];if(r){this.gl.uniform1i(r,l);let n=`${t}AspectRatio`,s=this.uniformLocations[n];if(s){let u=a.naturalWidth/a.naturalHeight;this.gl.uniform1f(s,u)}}};createTexture=t=>{let a=this.textures.get(t);a&&this.gl.deleteTexture(a),this.textureUnitMap.has(t)||this.textureUnitMap.set(t,this.textureUnitMap.size);let o=this.textureUnitMap.get(t);this.gl.activeTexture(this.gl.TEXTURE0+o);let l=this.gl.createTexture();return this.gl.bindTexture(this.gl.TEXTURE_2D,l),this.gl.texParameteri(this.gl.TEXTURE_2D,this.gl.TEXTURE_WRAP_S,this.gl.CLAMP_TO_EDGE),this.gl.texParameteri(this.gl.TEXTURE_2D,this.gl.TEXTURE_WRAP_T,this.gl.CLAMP_TO_EDGE),this.gl.texParameteri(this.gl.TEXTURE_2D,this.gl.TEXTURE_MIN_FILTER,this.gl.LINEAR),this.gl.texParameteri(this.gl.TEXTURE_2D,this.gl.TEXTURE_MAG_FILTER,this.gl.LINEAR),{texture:l,textureUnit:o}};areUniformValuesEqual=(t,a)=>t===a?!0:Array.isArray(t)&&Array.isArray(a)&&t.length===a.length?t.every((o,l)=>this.areUniformValuesEqual(o,a[l])):!1;setUniformValues=t=>{Object.entries(t).forEach(([a,o])=>{let l=o;if(o instanceof HTMLImageElement&&(l=`${o.src.slice(0,200)}|${o.naturalWidth}x${o.naturalHeight}`),this.areUniformValuesEqual(this.uniformCache[a],l))return;this.uniformCache[a]=l;let i=this.uniformLocations[a];if(!i){console.warn(`Uniform location for ${a} not found`);return}if(o instanceof HTMLImageElement)this.setTextureUniform(a,o);else if(Array.isArray(o)){let r=null,n=null;if(o[0]!==void 0&&Array.isArray(o[0])){let s=o[0].length;if(o.every(u=>u.length===s))r=o.flat(),n=s;else{console.warn(`All child arrays must be the same length for ${a}`);return}}else r=o,n=r.length;switch(n){case 2:this.gl.uniform2fv(i,r);break;case 3:this.gl.uniform3fv(i,r);break;case 4:this.gl.uniform4fv(i,r);break;case 9:this.gl.uniformMatrix3fv(i,!1,r);break;case 16:this.gl.uniformMatrix4fv(i,!1,r);break;default:console.warn(`Unsupported uniform array length: ${n}`)}}else typeof o=="number"?this.gl.uniform1f(i,o):typeof o=="boolean"?this.gl.uniform1i(i,o?1:0):console.warn(`Unsupported uniform type for ${a}: ${typeof o}`)})};getCurrentFrame=()=>this.currentFrame;setFrame=t=>{this.currentFrame=t,this.lastRenderTime=performance.now(),this.renderUnlessAnimating()};setSpeed=(t=1)=>{this.speed=t,this.updateCurrentSpeed()};updateCurrentSpeed=()=>{this.setCurrentSpeed(this.ownerDocument.hidden||!this.isInViewport?0:this.speed)};setCurrentSpeed=t=>{this.currentSpeed=t,this.rafId===null&&t!==0&&(this.lastRenderTime=performance.now(),this.rafId=requestAnimationFrame(this.render)),this.rafId!==null&&t===0&&(cancelAnimationFrame(this.rafId),this.rafId=null)};setMaxPixelCount=(t=km)=>{this.maxPixelCount=t,this.handleResize()};setMinPixelRatio=(t=2)=>{this.minPixelRatio=t,this.handleResize()};setUniforms=t=>{this.setUniformValues(t),this.providedUniforms={...this.providedUniforms,...t},this.renderUnlessAnimating()};renderUnlessAnimating=()=>{this.rafId===null&&this.render(performance.now())};handleDocumentVisibilityChange=()=>{this.updateCurrentSpeed()};dispose=()=>{this.hasBeenDisposed=!0,this.rafId!==null&&(cancelAnimationFrame(this.rafId),this.rafId=null),this.gl&&this.program&&(this.textures.forEach(t=>{this.gl.deleteTexture(t)}),this.textures.clear(),this.gl.deleteProgram(this.program),this.program=null,this.gl.bindBuffer(this.gl.ARRAY_BUFFER,null),this.gl.bindBuffer(this.gl.ELEMENT_ARRAY_BUFFER,null),this.gl.bindRenderbuffer(this.gl.RENDERBUFFER,null),this.gl.bindFramebuffer(this.gl.FRAMEBUFFER,null),this.gl.getError()),this.gl.getExtension("WEBGL_lose_context")?.loseContext(),this.resizeObserver&&(this.resizeObserver.disconnect(),this.resizeObserver=null),this.intersectionObserver&&(this.intersectionObserver.disconnect(),this.intersectionObserver=null),visualViewport?.removeEventListener("resize",this.handleVisualViewportChange),this.ownerDocument.removeEventListener("visibilitychange",this.handleDocumentVisibilityChange),this.uniformLocations={},this.canvasElement.remove(),delete this.parentElement.paperShaderMount}};function Qm(e,t,a){let o=e.createShader(t);return o?(e.shaderSource(o,a),e.compileShader(o),e.getShaderParameter(o,e.COMPILE_STATUS)?o:(console.error("An error occurred compiling the shaders: "+e.getShaderInfoLog(o)),e.deleteShader(o),null)):null}function F2(e,t,a){let o=e.getShaderPrecisionFormat(e.FRAGMENT_SHADER,e.MEDIUM_FLOAT),l=o?o.precision:null;l&&l<23&&(t=t.replace(/precision\s+(lowp|mediump)\s+float;/g,"precision highp float;"),a=a.replace(/precision\s+(lowp|mediump)\s+float/g,"precision highp float").replace(/\b(uniform|varying|attribute)\s+(lowp|mediump)\s+(\w+)/g,"$1 highp $3"));let i=Qm(e,e.VERTEX_SHADER,t),r=Qm(e,e.FRAGMENT_SHADER,a);if(!i||!r)return null;let n=e.createProgram();return n?(e.attachShader(n,i),e.attachShader(n,r),e.linkProgram(n),e.getProgramParameter(n,e.LINK_STATUS)?(e.detachShader(n,i),e.detachShader(n,r),e.deleteShader(i),e.deleteShader(r),n):(console.error("Unable to initialize the shader program: "+e.getProgramInfoLog(n)),e.deleteProgram(n),e.deleteShader(i),e.deleteShader(r),null)):null}var k2=`@layer paper-shaders {
  :where([data-paper-shader]) {
    isolation: isolate;
    position: relative;

    & > canvas {
      contain: strict;
      display: block;
      position: absolute;
      inset: 0;
      z-index: -1;
      width: 100%;
      height: 100%;
      border-radius: inherit;
      corner-shape: inherit;
    }
  }
}`;function Vs(e){return"paperShaderMount"in e}function Q2(){let e=navigator.userAgent.toLowerCase();return e.includes("safari")&&!e.includes("chrome")&&!e.includes("android")}function q2(e){let t=visualViewport?.scale??1,a=visualViewport?.width??window.innerWidth,o=window.innerWidth-e.documentElement.clientWidth,l=t*a+o,i=outerWidth/l,r=Math.round(100*i);return r%5===0?r/100:r===33?1/3:r===67?2/3:r===133?4/3:i}var w={fit:"contain",scale:1,rotation:0,offsetX:0,offsetY:0,originX:.5,originY:.5,worldWidth:0,worldHeight:0},D={fit:"none",scale:1,rotation:0,offsetX:0,offsetY:0,originX:.5,originY:.5,worldWidth:0,worldHeight:0},T={none:0,contain:1,cover:2};var R=`
#define TWO_PI 6.28318530718
#define PI 3.14159265358979323846
`,oe=`
vec2 rotate(vec2 uv, float th) {
  return mat2(cos(th), sin(th), -sin(th), cos(th)) * uv;
}
`,Ja=`
  float hash11(float p) {
    p = fract(p * 0.3183099) + 0.1;
    p *= p + 19.19;
    return fract(p * p);
  }
`,ke=`
  float hash21(vec2 p) {
    p = fract(p * vec2(0.3183099, 0.3678794)) + 0.1;
    p += dot(p, p + 19.19);
    return fract(p.x * p.y);
  }
`,qm=`
  vec2 hash22(vec2 p) {
    p = fract(p * vec2(0.3183099, 0.3678794)) + 0.1;
    p += dot(p, p.yx + 19.19);
    return fract(vec2(p.x * p.y, p.x + p.y));
  }
`,va=`
  float randomR(vec2 p) {
    vec2 uv = floor(p) / 100. + .5;
    return texture(u_noiseTexture, fract(uv)).r;
  }
`,fl=`
  vec2 randomGB(vec2 p) {
    vec2 uv = floor(p) / 100. + .5;
    return texture(u_noiseTexture, fract(uv)).gb;
  }
`,Se=`
  color += 1. / 256. * (fract(sin(dot(.014 * gl_FragCoord.xy, vec2(12.9898, 78.233))) * 43758.5453123) - .5);
`,bt=`
vec3 permute(vec3 x) { return mod(((x * 34.0) + 1.0) * x, 289.0); }
float snoise(vec2 v) {
  const vec4 C = vec4(0.211324865405187, 0.366025403784439,
    -0.577350269189626, 0.024390243902439);
  vec2 i = floor(v + dot(v, C.yy));
  vec2 x0 = v - i + dot(i, C.xx);
  vec2 i1;
  i1 = (x0.x > x0.y) ? vec2(1.0, 0.0) : vec2(0.0, 1.0);
  vec4 x12 = x0.xyxy + C.xxzz;
  x12.xy -= i1;
  i = mod(i, 289.0);
  vec3 p = permute(permute(i.y + vec3(0.0, i1.y, 1.0))
    + i.x + vec3(0.0, i1.x, 1.0));
  vec3 m = max(0.5 - vec3(dot(x0, x0), dot(x12.xy, x12.xy),
      dot(x12.zw, x12.zw)), 0.0);
  m = m * m;
  m = m * m;
  vec3 x = 2.0 * fract(p * C.www) - 1.0;
  vec3 h = abs(x) - 0.5;
  vec3 ox = floor(x + 0.5);
  vec3 a0 = x - ox;
  m *= 1.79284291400159 - 0.85373472095314 * (a0 * a0 + h * h);
  vec3 g;
  g.x = a0.x * x0.x + h.x * x0.y;
  g.yz = a0.yz * x12.xz + h.yz * x12.yw;
  return 130.0 * dot(m, g);
}
`;var _i={maxColorCount:10},Ns=`#version 300 es
precision mediump float;

uniform float u_time;

uniform vec4 u_colors[${_i.maxColorCount}];
uniform float u_colorsCount;

uniform float u_distortion;
uniform float u_swirl;
uniform float u_grainMixer;
uniform float u_grainOverlay;

in vec2 v_objectUV;
out vec4 fragColor;

${R}
${oe}
${ke}

float valueNoise(vec2 st) {
  vec2 i = floor(st);
  vec2 f = fract(st);
  float a = hash21(i);
  float b = hash21(i + vec2(1.0, 0.0));
  float c = hash21(i + vec2(0.0, 1.0));
  float d = hash21(i + vec2(1.0, 1.0));
  vec2 u = f * f * (3.0 - 2.0 * f);
  float x1 = mix(a, b, u.x);
  float x2 = mix(c, d, u.x);
  return mix(x1, x2, u.y);
}

float noise(vec2 n, vec2 seedOffset) {
  return valueNoise(n + seedOffset);
}

vec2 getPosition(int i, float t) {
  float a = float(i) * .37;
  float b = .6 + fract(float(i) / 3.) * .9;
  float c = .8 + fract(float(i + 1) / 4.);

  float x = sin(t * b + a);
  float y = cos(t * c + a * 1.5);

  return .5 + .5 * vec2(x, y);
}

void main() {
  vec2 uv = v_objectUV;
  uv += .5;
  vec2 grainUV = uv * 1000.;

  float mixerGrain = 0.;
  if (u_grainMixer > 0.) {
    mixerGrain = .4 * u_grainMixer * (noise(grainUV, vec2(0.)) - .5);
  }

  const float firstFrameOffset = 41.5;
  float t = .5 * (u_time + firstFrameOffset);

  float radius = smoothstep(0., 1., length(uv - .5));
  float center = 1. - radius;
  for (float i = 1.; i <= 2.; i++) {
    uv.x += u_distortion * center / i * sin(t + i * .4 * smoothstep(.0, 1., uv.y)) * cos(.2 * t + i * 2.4 * smoothstep(.0, 1., uv.y));
    uv.y += u_distortion * center / i * cos(t + i * 2. * smoothstep(.0, 1., uv.x));
  }

  vec2 uvRotated = uv;
  uvRotated -= vec2(.5);
  float angle = 3. * u_swirl * radius;
  uvRotated = rotate(uvRotated, -angle);
  uvRotated += vec2(.5);

  vec3 color = vec3(0.);
  float opacity = 0.;
  float totalWeight = 0.;

  for (int i = 0; i < ${_i.maxColorCount}; i++) {
    if (i >= int(u_colorsCount)) break;

    vec2 pos = getPosition(i, t) + mixerGrain;
    vec3 colorFraction = u_colors[i].rgb * u_colors[i].a;
    float opacityFraction = u_colors[i].a;

    float dist = length(uvRotated - pos);

    dist = pow(dist, 3.5);
    float weight = 1. / (dist + 1e-3);
    color += colorFraction * weight;
    opacity += opacityFraction * weight;
    totalWeight += weight;
  }

  color /= max(1e-4, totalWeight);
  opacity /= max(1e-4, totalWeight);

  if (u_grainOverlay > 0.) {
    float grainOverlay = valueNoise(rotate(grainUV, 1.) + vec2(3.));
    grainOverlay = mix(grainOverlay, valueNoise(rotate(grainUV, 2.) + vec2(-1.)), .5);
    grainOverlay = pow(grainOverlay, 1.3);

    float grainOverlayV = grainOverlay * 2. - 1.;
    vec3 grainOverlayColor = vec3(step(0., grainOverlayV));
    float grainOverlayStrength = (u_grainOverlay <= 1. ? u_grainOverlay : sqrt(u_grainOverlay)) * abs(grainOverlayV);
    grainOverlayStrength = pow(grainOverlayStrength, .8);
    color = mix(color, grainOverlayColor, min(1., .35 * grainOverlayStrength));

    opacity += .5 * grainOverlayStrength;
  }
  opacity = clamp(opacity, 0., 1.);

  fragColor = vec4(color, opacity);
}
`;var cl={maxColorCount:10,maxNoiseIterations:8},Ys=`#version 300 es
precision mediump float;

uniform float u_time;

uniform sampler2D u_noiseTexture;

uniform vec4 u_colorBack;
uniform vec4 u_colors[${cl.maxColorCount}];
uniform float u_colorsCount;

uniform float u_thickness;
uniform float u_radius;
uniform float u_innerShape;
uniform float u_noiseScale;
uniform float u_noiseIterations;

in vec2 v_objectUV;

out vec4 fragColor;

${R}
${va}
float valueNoise(vec2 st) {
  vec2 i = floor(st);
  vec2 f = fract(st);
  float a = randomR(i);
  float b = randomR(i + vec2(1.0, 0.0));
  float c = randomR(i + vec2(0.0, 1.0));
  float d = randomR(i + vec2(1.0, 1.0));
  vec2 u = f * f * (3.0 - 2.0 * f);
  float x1 = mix(a, b, u.x);
  float x2 = mix(c, d, u.x);
  return mix(x1, x2, u.y);
}
vec2 fbm(vec2 n0, vec2 n1) {
  vec2 total = vec2(0.0);
  float amplitude = .4;
  for (int i = 0; i < ${cl.maxNoiseIterations}; i++) {
    if (i >= int(u_noiseIterations)) break;
    total.x += valueNoise(n0) * amplitude;
    total.y += valueNoise(n1) * amplitude;
    n0 *= 1.99;
    n1 *= 1.99;
    amplitude *= 0.65;
  }
  return total;
}

float getNoise(vec2 uv, vec2 pUv, float t) {
  vec2 pUvLeft = pUv + .03 * t;
  float period = max(abs(u_noiseScale * TWO_PI), 1e-6);
  vec2 pUvRight = vec2(fract(pUv.x / period) * period, pUv.y) + .03 * t;
  vec2 noise = fbm(pUvLeft, pUvRight);
  return mix(noise.y, noise.x, smoothstep(-.25, .25, uv.x));
}

float getRingShape(vec2 uv) {
  float radius = u_radius;
  float thickness = u_thickness;

  float distance = length(uv);
  float ringValue = 1. - smoothstep(radius, radius + thickness, distance);
  ringValue *= smoothstep(radius - pow(u_innerShape, 3.) * thickness, radius, distance);

  return ringValue;
}

void main() {
  vec2 shape_uv = v_objectUV;

  float t = u_time;

  float cycleDuration = 3.;
  float period2 = 2.0 * cycleDuration;
  float localTime1 = fract((0.1 * t + cycleDuration) / period2) * period2;
  float localTime2 = fract((0.1 * t) / period2) * period2;
  float timeBlend = .5 + .5 * sin(.1 * t * PI / cycleDuration - .5 * PI);

  float atg = atan(shape_uv.y, shape_uv.x) + .001;
  float l = length(shape_uv);
  float radialOffset = .5 * l - inversesqrt(max(1e-4, l));
  vec2 polar_uv1 = vec2(atg, localTime1 - radialOffset) * u_noiseScale;
  vec2 polar_uv2 = vec2(atg, localTime2 - radialOffset) * u_noiseScale;

  float noise1 = getNoise(shape_uv, polar_uv1, t);
  float noise2 = getNoise(shape_uv, polar_uv2, t);

  float noise = mix(noise1, noise2, timeBlend);

  shape_uv *= (.8 + 1.2 * noise);

  float ringShape = getRingShape(shape_uv);

  float mixer = ringShape * ringShape * (u_colorsCount - 1.);
  int idxLast = int(u_colorsCount) - 1;
  vec4 gradient = u_colors[idxLast];
  gradient.rgb *= gradient.a;
  for (int i = ${cl.maxColorCount} - 2; i >= 0; i--) {
    float localT = clamp(mixer - float(idxLast - i - 1), 0., 1.);
    vec4 c = u_colors[i];
    c.rgb *= c.a;
    gradient = mix(gradient, c, localT);
  }

  vec3 color = gradient.rgb * ringShape;
  float opacity = gradient.a * ringShape;

  vec3 bgColor = u_colorBack.rgb * u_colorBack.a;
  color = color + bgColor * (1. - opacity);
  opacity = opacity + u_colorBack.a * (1. - opacity);

  ${Se}

  fragColor = vec4(color, opacity);
}
`;var Gs=`#version 300 es
precision mediump float;

uniform float u_time;

uniform vec4 u_colorFront;
uniform vec4 u_colorMid;
uniform vec4 u_colorBack;
uniform float u_brightness;
uniform float u_contrast;

in vec2 v_patternUV;

out vec4 fragColor;

${oe}

float neuroShape(vec2 uv, float t) {
  vec2 sine_acc = vec2(0.);
  vec2 res = vec2(0.);
  float scale = 8.;

  for (int j = 0; j < 15; j++) {
    uv = rotate(uv, 1.);
    sine_acc = rotate(sine_acc, 1.);
    vec2 layer = uv * scale + float(j) + sine_acc - t;
    sine_acc += sin(layer);
    res += (.5 + .5 * cos(layer)) / scale;
    scale *= (1.2);
  }
  return res.x + res.y;
}

void main() {
  vec2 shape_uv = v_patternUV;
  shape_uv *= .13;

  float t = .5 * u_time;

  float noise = neuroShape(shape_uv, t);

  noise = (1. + u_brightness) * noise * noise;
  noise = pow(noise, .7 + 6. * u_contrast);
  noise = min(1.4, noise);

  float blend = smoothstep(0.7, 1.4, noise);

  vec4 frontC = u_colorFront;
  frontC.rgb *= frontC.a;
  vec4 midC = u_colorMid;
  midC.rgb *= midC.a;
  vec4 blendFront = mix(midC, frontC, blend);

  float safeNoise = max(noise, 0.0);
  vec3 color = blendFront.rgb * safeNoise;
  float opacity = clamp(blendFront.a * safeNoise, 0., 1.);

  vec3 bgColor = u_colorBack.rgb * u_colorBack.a;
  color = color + bgColor * (1. - opacity);
  opacity = opacity + u_colorBack.a * (1. - opacity);

  ${Se}

  fragColor = vec4(color, opacity);
}
`;var xi={maxColorCount:10},Hs=`#version 300 es
precision mediump float;

uniform float u_time;

uniform sampler2D u_noiseTexture;

uniform vec4 u_colorBack;
uniform vec4 u_colors[${xi.maxColorCount}];
uniform float u_colorsCount;
uniform float u_stepsPerColor;
uniform float u_size;
uniform float u_sizeRange;
uniform float u_spreading;

in vec2 v_patternUV;

out vec4 fragColor;

${R}
${oe}
${va}
${fl}


vec3 voronoiShape(vec2 uv, float time) {
  vec2 i_uv = floor(uv);
  vec2 f_uv = fract(uv);

  float spreading = .25 * u_spreading;

  float minDist = 1.;
  vec2 randomizer = vec2(0.);
  for (int y = -1; y <= 1; y++) {
    for (int x = -1; x <= 1; x++) {
      vec2 tileOffset = vec2(float(x), float(y));
      vec2 rand = randomGB(i_uv + tileOffset);
      vec2 cellCenter = vec2(.5 + 1e-4);
      cellCenter += spreading * cos(time + TWO_PI * rand);
      cellCenter -= .5;
      cellCenter = rotate(cellCenter, randomR(vec2(rand.x, rand.y)) + .1 * time);
      cellCenter += .5;
      float dist = length(tileOffset + cellCenter - f_uv);
      if (dist < minDist) {
        minDist = dist;
        randomizer = rand;
      }
    }
  }

  return vec3(minDist, randomizer);
}

void main() {

  vec2 shape_uv = v_patternUV;
  shape_uv *= 1.5;

  const float firstFrameOffset = -10.;
  float t = u_time + firstFrameOffset;

  vec3 voronoi = voronoiShape(shape_uv, t) + 1e-4;

  float radius = .25 * u_size - .5 * u_sizeRange * voronoi[2];
  float dist = voronoi[0];
  float edgeWidth = fwidth(dist);
  float dots = 1. - smoothstep(radius - edgeWidth, radius + edgeWidth, dist);

  float shape = voronoi[1];

  float mixer = (shape - .5 / u_colorsCount) * u_colorsCount;
  float steps = max(1., u_stepsPerColor);

  vec4 gradient = u_colors[0];
  gradient.rgb *= gradient.a;
  for (int i = 1; i < ${xi.maxColorCount}; i++) {
    if (i >= int(u_colorsCount)) break;
    float localT = clamp(mixer - float(i - 1), 0.0, 1.0);
    localT = round(localT * steps) / steps;
    vec4 c = u_colors[i];
    c.rgb *= c.a;
    gradient = mix(gradient, c, localT);
  }

  if ((mixer < 0.) || (mixer > (u_colorsCount - 1.))) {
    float localT = mixer + 1.;
    if (mixer > (u_colorsCount - 1.)) {
      localT = mixer - (u_colorsCount - 1.);
    }
    localT = round(localT * steps) / steps;
    vec4 cFst = u_colors[0];
    cFst.rgb *= cFst.a;
    vec4 cLast = u_colors[int(u_colorsCount - 1.)];
    cLast.rgb *= cLast.a;
    gradient = mix(cLast, cFst, localT);
  }

  vec3 color = gradient.rgb * dots;
  float opacity = gradient.a * dots;

  vec3 bgColor = u_colorBack.rgb * u_colorBack.a;
  color = color + bgColor * (1. - opacity);
  opacity = opacity + u_colorBack.a * (1. - opacity);

  fragColor = vec4(color, opacity);
}
`;var Fs=`#version 300 es
precision mediump float;

uniform vec4 u_colorBack;
uniform vec4 u_colorFill;
uniform vec4 u_colorStroke;
uniform float u_dotSize;
uniform float u_gapX;
uniform float u_gapY;
uniform float u_strokeWidth;
uniform float u_sizeRange;
uniform float u_opacityRange;
uniform float u_shape;

in vec2 v_patternUV;

out vec4 fragColor;

${R}
${bt}

float polygon(vec2 p, float N, float rot) {
  float a = atan(p.x, p.y) + rot;
  float r = TWO_PI / float(N);

  return cos(floor(.5 + a / r) * r - a) * length(p);
}

void main() {

  // x100 is a default multiplier between vertex and fragmant shaders
  // we use it to avoid UV presision issues
  vec2 shape_uv = 100. * v_patternUV;

  vec2 gap = max(abs(vec2(u_gapX, u_gapY)), vec2(1e-6));
  vec2 grid = fract(shape_uv / gap) + 1e-4;
  vec2 grid_idx = floor(shape_uv / gap);
  float sizeRandomizer = .5 + .8 * snoise(2. * vec2(grid_idx.x * 100., grid_idx.y));
  float opacity_randomizer = .5 + .7 * snoise(2. * vec2(grid_idx.y, grid_idx.x));

  vec2 center = vec2(0.5) - 1e-3;
  vec2 p = (grid - center) * vec2(u_gapX, u_gapY);

  float baseSize = u_dotSize * (1. - sizeRandomizer * u_sizeRange);
  float strokeWidth = u_strokeWidth * (1. - sizeRandomizer * u_sizeRange);

  float dist;
  if (u_shape < 0.5) {
    // Circle
    dist = length(p);
  } else if (u_shape < 1.5) {
    // Diamond
    strokeWidth *= 1.5;
    dist = polygon(1.5 * p, 4., .25 * PI);
  } else if (u_shape < 2.5) {
    // Square
    dist = polygon(1.03 * p, 4., 1e-3);
  } else {
    // Triangle
    strokeWidth *= 1.5;
    p = p * 2. - 1.;
    p *= .9;
    p.y = 1. - p.y;
    p.y -= .75 * baseSize;
    dist = polygon(p, 3., 1e-3);
  }

  float edgeWidth = fwidth(dist);
  float shapeOuter = 1. - smoothstep(baseSize - edgeWidth, baseSize + edgeWidth, dist - strokeWidth);
  float shapeInner = 1. - smoothstep(baseSize - edgeWidth, baseSize + edgeWidth, dist);
  float stroke = shapeOuter - shapeInner;

  float dotOpacity = clamp(1. - opacity_randomizer * u_opacityRange, 0., 1.);
  stroke *= dotOpacity;
  shapeInner *= dotOpacity;

  stroke *= u_colorStroke.a;
  shapeInner *= u_colorFill.a;

  vec3 color = vec3(0.);
  color += stroke * u_colorStroke.rgb;
  color += shapeInner * u_colorFill.rgb;
  color += (1. - shapeInner - stroke) * u_colorBack.rgb * u_colorBack.a;

  float opacity = 0.;
  opacity += stroke;
  opacity += shapeInner;
  opacity += (1. - opacity) * u_colorBack.a;

  fragColor = vec4(color, opacity);
}
`,ks={circle:0,diamond:1,square:2,triangle:3};var yi={maxColorCount:10},Qs=`#version 300 es
precision mediump float;

uniform float u_time;

uniform vec4 u_colors[${yi.maxColorCount}];
uniform float u_colorsCount;
uniform float u_stepsPerColor;
uniform float u_softness;

in vec2 v_patternUV;

out vec4 fragColor;

${bt}

float getNoise(vec2 uv, float t) {
  float noise = .5 * snoise(uv - vec2(0., .3 * t));
  noise += .5 * snoise(2. * uv + vec2(0., .32 * t));

  return noise;
}

float steppedSmooth(float m, float steps, float softness) {
  float stepT = floor(m * steps) / steps;
  float f = m * steps - floor(m * steps);
  float fw = steps * fwidth(m);
  float s = clamp(softness, 0., .5);
  float smoothed = smoothstep(.5 - s, min(1., .5 + s + fw), f);
  smoothed = mix(smoothed, f, clamp(2. * softness - 1., 0., 1.));
  return stepT + smoothed / steps;
}

void main() {
  vec2 shape_uv = v_patternUV;
  shape_uv *= .1;

  float t = .2 * u_time;

  float shape = .5 + .5 * getNoise(shape_uv, t);

  float mixer = (shape - .5 / u_colorsCount) * u_colorsCount;

  float steps = max(1., u_stepsPerColor);

  vec4 gradient = u_colors[0];
  gradient.rgb *= gradient.a;
  for (int i = 1; i < ${yi.maxColorCount}; i++) {
    if (i >= int(u_colorsCount)) break;

    float localM = clamp(mixer - float(i - 1), 0., 1.);
    localM = steppedSmooth(localM, steps, u_softness);

    vec4 c = u_colors[i];
    c.rgb *= c.a;
    gradient = mix(gradient, c, localM);
  }

  if ((mixer < 0.) || (mixer > (u_colorsCount - 1.))) {
    float localM = mixer + 1.;
    if (mixer > (u_colorsCount - 1.)) {
      localM = mixer - (u_colorsCount - 1.);
    }
    localM = steppedSmooth(localM, steps, u_softness);
    vec4 cFst = u_colors[0];
    cFst.rgb *= cFst.a;
    vec4 cLast = u_colors[int(u_colorsCount - 1.)];
    cLast.rgb *= cLast.a;
    gradient = mix(cLast, cFst, localM);
  }

  vec3 color = gradient.rgb;
  float opacity = gradient.a;

  ${Se}

  fragColor = vec4(color, opacity);
}
`;var ml={maxColorCount:8,maxBallsCount:20},qs=`#version 300 es
precision mediump float;

uniform float u_time;

uniform sampler2D u_noiseTexture;

uniform vec4 u_colorBack;
uniform vec4 u_colors[${ml.maxColorCount}];
uniform float u_colorsCount;
uniform float u_size;
uniform float u_count;

in vec2 v_objectUV;

out vec4 fragColor;

${R}
${va}
float noise(float x) {
  float i = floor(x);
  float f = fract(x);
  float u = f * f * (3.0 - 2.0 * f);
  vec2 p0 = vec2(i, 0.0);
  vec2 p1 = vec2(i + 1.0, 0.0);
  return mix(randomR(p0), randomR(p1), u);
}

float getBallShape(vec2 uv, vec2 c, float p) {
  float s = .5 * length(uv - c);
  s = 1. - clamp(s, 0., 1.);
  s = pow(s, p);
  return s;
}

void main() {
  vec2 shape_uv = v_objectUV;

  shape_uv += .5;

  const float firstFrameOffset = 2503.4;
  float t = .2 * (u_time + firstFrameOffset);

  vec3 totalColor = vec3(0.);
  float totalShape = 0.;
  float totalOpacity = 0.;

  for (int i = 0; i < ${ml.maxBallsCount}; i++) {
    if (i >= int(ceil(u_count))) break;

    float idxFract = float(i) / float(${ml.maxBallsCount});
    float angle = TWO_PI * idxFract;

    float speed = 1. - .2 * idxFract;
    float noiseX = noise(angle * 10. + float(i) + t * speed);
    float noiseY = noise(angle * 20. + float(i) - t * speed);

    vec2 pos = vec2(.5) + 1e-4 + .9 * (vec2(noiseX, noiseY) - .5);

    int safeIndex = i % int(u_colorsCount + 0.5);
    vec4 ballColor = u_colors[safeIndex];
    ballColor.rgb *= ballColor.a;

    float sizeFrac = 1.;
    if (float(i) > floor(u_count - 1.)) {
      sizeFrac *= fract(u_count);
    }

    float shape = getBallShape(shape_uv, pos, 45. - 30. * u_size * sizeFrac);
    shape *= pow(u_size, .2);
    shape = smoothstep(0., 1., shape);

    totalColor += ballColor.rgb * shape;
    totalShape += shape;
    totalOpacity += ballColor.a * shape;
  }

  totalColor /= max(totalShape, 1e-4);
  totalOpacity /= max(totalShape, 1e-4);

  float edge_width = fwidth(totalShape);
  float finalShape = smoothstep(.4, .4 + edge_width, totalShape);

  vec3 color = totalColor * finalShape;
  float opacity = totalOpacity * finalShape;

  vec3 bgColor = u_colorBack.rgb * u_colorBack.a;
  color = color + bgColor * (1. - opacity);
  opacity = opacity + u_colorBack.a * (1. - opacity);

  ${Se}

  fragColor = vec4(color, opacity);
}
`;var Xs=`#version 300 es
precision mediump float;

uniform float u_time;

uniform vec4 u_colorFront;
uniform vec4 u_colorBack;
uniform float u_proportion;
uniform float u_softness;
uniform float u_octaveCount;
uniform float u_persistence;
uniform float u_lacunarity;

in vec2 v_patternUV;

out vec4 fragColor;

${R}
${Ja}
${ke}

float hash31(vec3 p) {
  p = fract(p * 0.3183099) + 0.1;
  p += dot(p, p.yzx + 19.19);
  return fract(p.x * (p.y + p.z));
}

vec3 gradientPredefined(float hash) {
  int idx = int(hash * 12.0) % 12;

  if (idx == 0) return vec3(1, 1, 0);
  if (idx == 1) return vec3(-1, 1, 0);
  if (idx == 2) return vec3(1, -1, 0);
  if (idx == 3) return vec3(-1, -1, 0);
  if (idx == 4) return vec3(1, 0, 1);
  if (idx == 5) return vec3(-1, 0, 1);
  if (idx == 6) return vec3(1, 0, -1);
  if (idx == 7) return vec3(-1, 0, -1);
  if (idx == 8) return vec3(0, 1, 1);
  if (idx == 9) return vec3(0, -1, 1);
  if (idx == 10) return vec3(0, 1, -1);
  return vec3(0, -1, -1);// idx == 11
}

float interpolateSafe(float v000, float v001, float v010, float v011,
float v100, float v101, float v110, float v111, vec3 t) {
  t = clamp(t, 0.0, 1.0);

  float v00 = mix(v000, v100, t.x);
  float v01 = mix(v001, v101, t.x);
  float v10 = mix(v010, v110, t.x);
  float v11 = mix(v011, v111, t.x);

  float v0 = mix(v00, v10, t.y);
  float v1 = mix(v01, v11, t.y);

  return mix(v0, v1, t.z);
}

vec3 fade(vec3 t) {
  return t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
}

float perlinNoise(vec3 position, float seed) {
  position += vec3(seed * 127.1, seed * 311.7, seed * 74.7);

  vec3 i = floor(position);
  vec3 f = fract(position);
  float h000 = hash31(i);
  float h001 = hash31(i + vec3(0, 0, 1));
  float h010 = hash31(i + vec3(0, 1, 0));
  float h011 = hash31(i + vec3(0, 1, 1));
  float h100 = hash31(i + vec3(1, 0, 0));
  float h101 = hash31(i + vec3(1, 0, 1));
  float h110 = hash31(i + vec3(1, 1, 0));
  float h111 = hash31(i + vec3(1, 1, 1));
  vec3 g000 = gradientPredefined(h000);
  vec3 g001 = gradientPredefined(h001);
  vec3 g010 = gradientPredefined(h010);
  vec3 g011 = gradientPredefined(h011);
  vec3 g100 = gradientPredefined(h100);
  vec3 g101 = gradientPredefined(h101);
  vec3 g110 = gradientPredefined(h110);
  vec3 g111 = gradientPredefined(h111);
  float v000 = dot(g000, f - vec3(0, 0, 0));
  float v001 = dot(g001, f - vec3(0, 0, 1));
  float v010 = dot(g010, f - vec3(0, 1, 0));
  float v011 = dot(g011, f - vec3(0, 1, 1));
  float v100 = dot(g100, f - vec3(1, 0, 0));
  float v101 = dot(g101, f - vec3(1, 0, 1));
  float v110 = dot(g110, f - vec3(1, 1, 0));
  float v111 = dot(g111, f - vec3(1, 1, 1));

  vec3 u = fade(f);
  return interpolateSafe(v000, v001, v010, v011, v100, v101, v110, v111, u);
}

float p_noise(vec3 position, int octaveCount, float persistence, float lacunarity) {
  float value = 0.0;
  float amplitude = 1.0;
  float frequency = 10.0;
  octaveCount = clamp(octaveCount, 1, 8);

  for (int i = 0; i < octaveCount; i++) {
    float seed = float(i) * 0.7319;
    value += perlinNoise(position * frequency, seed) * amplitude;
    amplitude *= persistence;
    frequency *= lacunarity;
  }
  return value;
}

float get_max_amp(float persistence, float octaveCount) {
  persistence = clamp(persistence * 0.999, 0.0, 0.999);
  octaveCount = clamp(octaveCount, 1.0, 8.0);

  return (1.0 - pow(persistence, octaveCount)) / max(1e-4, (1.0 - persistence));
}

void main() {
  vec2 uv = v_patternUV;
  uv *= .5;

  float t = .2 * u_time;

  vec3 p = vec3(uv, t);

  float octCount = floor(u_octaveCount);
  float noise = p_noise(p, int(octCount), u_persistence, u_lacunarity);

  float max_amp = get_max_amp(u_persistence, octCount);
  float noise_normalized = clamp((noise + max_amp) / max(1e-4, (2. * max_amp)) + (u_proportion - .5), 0.0, 1.0);
  float sharpness = max(u_softness, 0.);
  float smooth_w = 0.5 * max(fwidth(noise_normalized), 0.001);
  float res = smoothstep(
  .5 - .5 * sharpness - smooth_w,
  .5 + .5 * sharpness + smooth_w,
  noise_normalized
  );

  vec3 fgColor = u_colorFront.rgb * u_colorFront.a;
  float fgOpacity = u_colorFront.a;
  vec3 bgColor = u_colorBack.rgb * u_colorBack.a;
  float bgOpacity = u_colorBack.a;

  vec3 color = fgColor * res;
  float opacity = fgOpacity * res;

  color += bgColor * (1. - opacity);
  opacity += bgOpacity * (1. - opacity);

  ${Se}

  fragColor = vec4(color, opacity);
}
`;var Si={maxColorCount:5},Ls=`#version 300 es
precision mediump float;

uniform float u_time;

uniform float u_scale;

uniform sampler2D u_noiseTexture;

uniform vec4 u_colors[${Si.maxColorCount}];
uniform float u_colorsCount;

uniform float u_stepsPerColor;
uniform vec4 u_colorGlow;
uniform vec4 u_colorGap;
uniform float u_distortion;
uniform float u_gap;
uniform float u_glow;

in vec2 v_patternUV;

out vec4 fragColor;

${R}
${fl}

vec4 voronoi(vec2 x, float t) {
  vec2 ip = floor(x);
  vec2 fp = fract(x);

  vec2 mg, mr;
  float md = 8.;
  float rand = 0.;

  for (int j = -1; j <= 1; j++) {
    for (int i = -1; i <= 1; i++) {
      vec2 g = vec2(float(i), float(j));
      vec2 o = randomGB(ip + g);
      float raw_hash = o.x;
      o = .5 + u_distortion * sin(t + TWO_PI * o);
      vec2 r = g + o - fp;
      float d = dot(r, r);

      if (d < md) {
        md = d;
        mr = r;
        mg = g;
        rand = raw_hash;
      }
    }
  }

  md = 8.;
  for (int j = -2; j <= 2; j++) {
    for (int i = -2; i <= 2; i++) {
      vec2 g = mg + vec2(float(i), float(j));
      vec2 o = randomGB(ip + g);
      o = .5 + u_distortion * sin(t + TWO_PI * o);
      vec2 r = g + o - fp;
      if (dot(mr - r, mr - r) > .00001) {
        md = min(md, dot(.5 * (mr + r), normalize(r - mr)));
      }
    }
  }

  return vec4(md, mr, rand);
}

void main() {
  vec2 shape_uv = v_patternUV;
  shape_uv *= 1.25;

  float t = u_time;

  vec4 voronoiRes = voronoi(shape_uv, t);

  float shape = clamp(voronoiRes.w, 0., 1.);
  float mixer = (shape - .5 / u_colorsCount) * u_colorsCount;
  float steps = max(1., u_stepsPerColor);

  vec4 gradient = u_colors[0];
  gradient.rgb *= gradient.a;
  for (int i = 1; i < ${Si.maxColorCount}; i++) {
    if (i >= int(u_colorsCount)) break;
    float localT = clamp(mixer - float(i - 1), 0.0, 1.0);
    localT = round(localT * steps) / steps;
    vec4 c = u_colors[i];
    c.rgb *= c.a;
    gradient = mix(gradient, c, localT);
  }

  if ((mixer < 0.) || (mixer > (u_colorsCount - 1.))) {
    float localT = mixer + 1.;
    if (mixer > (u_colorsCount - 1.)) {
      localT = mixer - (u_colorsCount - 1.);
    }
    localT = round(localT * steps) / steps;
    vec4 cFst = u_colors[0];
    cFst.rgb *= cFst.a;
    vec4 cLast = u_colors[int(u_colorsCount - 1.)];
    cLast.rgb *= cLast.a;
    gradient = mix(cLast, cFst, localT);
  }

  vec3 cellColor = gradient.rgb;
  float cellOpacity = gradient.a;

  float glows = length(voronoiRes.yz * u_glow);
  glows = pow(glows, 1.5);

  vec3 color = mix(cellColor, u_colorGlow.rgb * u_colorGlow.a, u_colorGlow.a * glows);
  float opacity = cellOpacity + u_colorGlow.a * glows;

  float edge = voronoiRes.x;
  float smoothEdge = .02 / (2. * u_scale) * (1. + .5 * u_gap);
  edge = smoothstep(u_gap - smoothEdge, u_gap + smoothEdge, edge);

  color = mix(u_colorGap.rgb * u_colorGap.a, color, edge);
  opacity = mix(u_colorGap.a, opacity, edge);

  fragColor = vec4(color, opacity);
}
`;var Is=`#version 300 es
precision mediump float;

uniform vec4 u_colorFront;
uniform vec4 u_colorBack;
uniform float u_shape;
uniform float u_frequency;
uniform float u_amplitude;
uniform float u_spacing;
uniform float u_proportion;
uniform float u_softness;

in vec2 v_patternUV;

out vec4 fragColor;

${R}

void main() {
  vec2 shape_uv = v_patternUV;
  shape_uv *= 4.;

  float wave = .5 * cos(shape_uv.x * u_frequency * TWO_PI);
  float zigzag = 2. * abs(fract(shape_uv.x * u_frequency) - .5);
  float irregular = sin(shape_uv.x * .25 * u_frequency * TWO_PI) * cos(shape_uv.x * u_frequency * TWO_PI);
  float irregular2 = .75 * (sin(shape_uv.x * u_frequency * TWO_PI) + .5 * cos(shape_uv.x * .5 * u_frequency * TWO_PI));

  float offset = mix(zigzag, wave, smoothstep(0., 1., u_shape));
  offset = mix(offset, irregular, smoothstep(1., 2., u_shape));
  offset = mix(offset, irregular2, smoothstep(2., 3., u_shape));
  offset *= 2. * u_amplitude;

  float spacing = (.001 + u_spacing);
  float shape = .5 + .5 * sin((shape_uv.y + offset) * PI / spacing);

  float aa = .0001 + fwidth(shape);
  float dc = 1. - clamp(u_proportion, 0., 1.);
  float e0 = dc - u_softness - aa;
  float e1 = dc + u_softness + aa;
  float res = smoothstep(min(e0, e1), max(e0, e1), shape);

  vec3 fgColor = u_colorFront.rgb * u_colorFront.a;
  float fgOpacity = u_colorFront.a;
  vec3 bgColor = u_colorBack.rgb * u_colorBack.a;
  float bgOpacity = u_colorBack.a;

  vec3 color = fgColor * res;
  float opacity = fgOpacity * res;

  color += bgColor * (1. - opacity);
  opacity += bgOpacity * (1. - opacity);

  fragColor = vec4(color, opacity);
}
`;var bi={maxColorCount:10},js=`#version 300 es
precision mediump float;

uniform float u_time;

uniform sampler2D u_noiseTexture;

uniform vec4 u_colors[${bi.maxColorCount}];
uniform float u_colorsCount;
uniform float u_proportion;
uniform float u_softness;
uniform float u_shape;
uniform float u_shapeScale;
uniform float u_distortion;
uniform float u_swirl;
uniform float u_swirlIterations;

in vec2 v_patternUV;

out vec4 fragColor;

${R}
${oe}
float randomG(vec2 p) {
  vec2 uv = floor(p) / 100. + .5;
  return texture(u_noiseTexture, fract(uv)).g;
}
float valueNoise(vec2 st) {
  vec2 i = floor(st);
  vec2 f = fract(st);
  float a = randomG(i);
  float b = randomG(i + vec2(1.0, 0.0));
  float c = randomG(i + vec2(0.0, 1.0));
  float d = randomG(i + vec2(1.0, 1.0));
  vec2 u = f * f * (3.0 - 2.0 * f);
  float x1 = mix(a, b, u.x);
  float x2 = mix(c, d, u.x);
  return mix(x1, x2, u.y);
}


void main() {
  vec2 uv = v_patternUV;
  uv *= .5;

  const float firstFrameOffset = 118.;
  float t = 0.0625 * (u_time + firstFrameOffset);

  float n1 = valueNoise(uv * 1. + t);
  float n2 = valueNoise(uv * 2. - t);
  float angle = n1 * TWO_PI;
  uv.x += 4. * u_distortion * n2 * cos(angle);
  uv.y += 4. * u_distortion * n2 * sin(angle);

  float swirl = u_swirl;
  for (int i = 1; i <= 20; i++) {
    if (i >= int(u_swirlIterations)) break;
    float iFloat = float(i);
    uv.x += swirl / iFloat * cos(t + iFloat * 1.5 * uv.y);
    uv.y += swirl / iFloat * cos(t + iFloat * 1. * uv.x);
  }

  float proportion = u_proportion;

  float shape = 0.;
  if (u_shape < .5) {
    vec2 checksShape_uv = uv * (.5 + 3.5 * u_shapeScale);
    shape = .5 + .5 * sin(checksShape_uv.x) * cos(checksShape_uv.y);
    shape += .48 * sign(proportion - .5) * pow(abs(proportion - .5), .5);
  } else if (u_shape < 1.5) {
    vec2 stripesShape_uv = uv * (2. * u_shapeScale);
    float f = fract(stripesShape_uv.y);
    shape = smoothstep(.0, .55, f) * (1.0 - smoothstep(.45, 1., f));
    shape += .48 * sign(proportion - .5) * pow(abs(proportion - .5), .5);
  } else {
    float shapeScaling = 5. * (1. - u_shapeScale);
    float e0 = 0.45 - shapeScaling;
    float e1 = 0.55 + shapeScaling;
    shape = smoothstep(min(e0, e1), max(e0, e1), 1.0 - uv.y + 0.3 * (proportion - 0.5));
  }

  float mixer = shape * (u_colorsCount - 1.);
  vec4 gradient = u_colors[0];
  gradient.rgb *= gradient.a;
  float aa = fwidth(shape);
  for (int i = 1; i < ${bi.maxColorCount}; i++) {
    if (i >= int(u_colorsCount)) break;
    float m = clamp(mixer - float(i - 1), 0.0, 1.0);

    float localMixerStart = floor(m);
    float softness = .5 * u_softness + fwidth(m);
    float smoothed = smoothstep(max(0., .5 - softness - aa), min(1., .5 + softness + aa), m - localMixerStart);
    float stepped = localMixerStart + smoothed;

    m = mix(stepped, m, u_softness);

    vec4 c = u_colors[i];
    c.rgb *= c.a;
    gradient = mix(gradient, c, m);
  }

  vec3 color = gradient.rgb;
  float opacity = gradient.a;

  ${Se}

  fragColor = vec4(color, opacity);
}
`,Ks={checks:0,stripes:1,edge:2};var Ai={maxColorCount:5},Zs=`#version 300 es
precision mediump float;

uniform float u_time;

uniform sampler2D u_noiseTexture;

uniform vec4 u_colorBack;
uniform vec4 u_colorBloom;
uniform vec4 u_colors[${Ai.maxColorCount}];
uniform float u_colorsCount;

uniform float u_density;
uniform float u_spotty;
uniform float u_midSize;
uniform float u_midIntensity;
uniform float u_intensity;
uniform float u_bloom;

in vec2 v_objectUV;

out vec4 fragColor;

${R}
${oe}
${va}
float valueNoise(vec2 st) {
  vec2 i = floor(st);
  vec2 f = fract(st);
  float a = randomR(i);
  float b = randomR(i + vec2(1.0, 0.0));
  float c = randomR(i + vec2(0.0, 1.0));
  float d = randomR(i + vec2(1.0, 1.0));
  vec2 u = f * f * (3.0 - 2.0 * f);
  float x1 = mix(a, b, u.x);
  float x2 = mix(c, d, u.x);
  return mix(x1, x2, u.y);
}

${Ja}

float raysShape(vec2 uv, float r, float freq, float intensity) {
  float a = atan(uv.y, uv.x);
  vec2 left = vec2(a * freq, r);
  vec2 right = vec2(fract(a / TWO_PI) * TWO_PI * freq, r);
  float n_left = pow(valueNoise(left), intensity);
  float n_right = pow(valueNoise(right), intensity);
  float shape = mix(n_right, n_left, smoothstep(-.15, .15, uv.x));
  return shape;
}

void main() {
  vec2 shape_uv = v_objectUV;

  float t = .2 * u_time;

  float radius = length(shape_uv);
  float spots = 6.5 * abs(u_spotty);

  float intensity = u_intensity <= 1. ? 4. - 3. * u_intensity : 1. / u_intensity;

  float midSize = 10. * abs(u_midSize);
  float ms_lo = 0.02 * midSize;
  float ms_hi = max(midSize, 1e-6);
  float middleShape = pow(u_midIntensity, 0.3) * (1. - smoothstep(ms_lo, ms_hi, 3.0 * radius));
  middleShape = pow(middleShape, 5.0);

  vec3 accumColor = vec3(0.0);
  float accumAlpha = 0.0;

  for (int i = 0; i < ${Ai.maxColorCount}; i++) {
    if (i >= int(u_colorsCount)) break;

    vec2 rotatedUV = rotate(shape_uv, float(i) + 1.0);

    float r1 = radius * (1.0 + 0.4 * float(i)) - 3.0 * t;
    float r2 = 0.5 * radius * (1.0 + spots) - 2.0 * t;
    float density = 6. * u_density + step(.5, u_density) * pow(4.5 * (u_density - .5), 4.);
    float f = mix(1.0, 3.0 + 0.5 * float(i), hash11(float(i) * 15.)) * density;

    float ray = raysShape(rotatedUV, r1, 5.0 * f, intensity);
    ray *= raysShape(rotatedUV, r2, 4.0 * f, intensity);
    ray += (1. + 4. * ray) * middleShape;
    ray = clamp(ray, 0.0, 1.0);

    float srcAlpha = u_colors[i].a * ray;
    vec3 srcColor = u_colors[i].rgb * srcAlpha;

    vec3 alphaBlendColor = accumColor + (1.0 - accumAlpha) * srcColor;
    float alphaBlendAlpha = accumAlpha + (1.0 - accumAlpha) * srcAlpha;

    vec3 addBlendColor = accumColor + srcColor;
    float addBlendAlpha = accumAlpha + srcAlpha;

    accumColor = mix(alphaBlendColor, addBlendColor, u_bloom);
    accumAlpha = mix(alphaBlendAlpha, addBlendAlpha, u_bloom);
  }

  float overlayAlpha = u_colorBloom.a;
  vec3 overlayColor = u_colorBloom.rgb * overlayAlpha;

  vec3 colorWithOverlay = accumColor + accumAlpha * overlayColor;
  accumColor = mix(accumColor, colorWithOverlay, u_bloom);

  vec3 bgColor = u_colorBack.rgb * u_colorBack.a;

  vec3 color = accumColor + (1. - accumAlpha) * bgColor;
  float opacity = accumAlpha + (1. - accumAlpha) * u_colorBack.a;
  color = clamp(color, 0., 1.);
  opacity = clamp(opacity, 0., 1.);

  ${Se}

  fragColor = vec4(color, opacity);
}
`;var Ps=`#version 300 es
precision mediump float;

uniform float u_time;

uniform vec4 u_colorBack;
uniform vec4 u_colorFront;
uniform float u_density;
uniform float u_distortion;
uniform float u_strokeWidth;
uniform float u_strokeCap;
uniform float u_strokeTaper;
uniform float u_noise;
uniform float u_noiseFrequency;
uniform float u_softness;

in vec2 v_patternUV;

out vec4 fragColor;

${R}
${bt}

void main() {
  vec2 uv = 2. * v_patternUV;

  float t = u_time;
  float r = max(length(uv), 1e-6);
  float density = clamp(u_density, 0., 1.);
  float l = pow(r, density);
  float angle = atan(uv.y, uv.x) - t;
  float angleNormalised = angle / TWO_PI;

  if (u_noise > 0.) {
    angleNormalised += .125 * u_noise * snoise(16. * pow(u_noiseFrequency, 3.) * uv);
  }

  float offset = l + angleNormalised;
  offset -= u_distortion * (sin(4. * l - .5 * t) * cos(PI + l + .5 * t));
  float stripe = fract(offset);

  float shape = 2. * abs(stripe - .5);

  vec2 uvDx = dFdx(uv);
  vec2 uvDy = dFdy(uv);
  float rGrad = max(r, 1e-3);
  vec2 angleGrad = vec2(uv.x * uvDx.y - uv.y * uvDx.x, uv.x * uvDy.y - uv.y * uvDy.x) / rGrad / rGrad / TWO_PI;
  float smoothOffset = offset - angle / TWO_PI;
  vec2 offsetGrad = vec2(dFdx(smoothOffset), dFdy(smoothOffset)) + angleGrad;
  float fw = length(offsetGrad);
  float pixelSize = fw;
  float softness = u_softness;

  float cap = sqrt(sqrt(density)) * clamp(u_strokeCap, 0., 1.);
  if (cap > 0.) {
    float capDensity = max(density, 1e-3);
    float radialGrad = capDensity * l / r;
    float widthFix = radialGrad / length(vec2(radialGrad, 1. / (TWO_PI * r)));
    widthFix = mix(1., widthFix, sqrt(cap));
    float strokeDist = .5 * (1. - shape) * widthFix;
    float halfWidth = .5 * clamp(u_strokeWidth, 0., 1.);
    float capU = (1. - cap) * halfWidth;
    float capAngle = t - TWO_PI * (capU - u_distortion * sin(4. * capU - .5 * t) * cos(PI + capU + .5 * t));
    vec2 capCenter = pow(capU, 1. / capDensity) * vec2(cos(capAngle), sin(capAngle));
    float capDist = length(uv - capCenter) * max(capDensity * pow(.5, capDensity - 1.), 1.);
    float blend = max(cap * halfWidth, 1e-4);
    capDist += (1. - cap) * halfWidth;
    float h = clamp(.5 + .5 * (capDist - strokeDist) / blend, 0., 1.);
    float dist = mix(capDist, strokeDist, h) - blend * h * (1. - h);
    float capShape = 1. - 2. * dist;
    float distPixel = length(vec2(dFdx(dist), dFdy(dist)));
    float grow = step(shape, capShape);
    pixelSize = mix(pixelSize, mix(distPixel, fw * widthFix, step(1., h)), grow);
    vec2 capGrad = vec2(dFdx(capDist), dFdy(capDist));
    vec2 strokeGrad = widthFix * offsetGrad;
    float side = clamp(4. * sin(TWO_PI * stripe), -1., 1.);
    float blended = length(mix(capGrad, sign(side) * strokeGrad, h));
    float crossing = length(vec2((1. - h) * length(capGrad), h * length(strokeGrad)));
    softness *= mix(crossing, blended, abs(side) * (1. - smoothstep(.1, .5, u_softness))) / max(fw, 1e-5);
    shape = max(shape, capShape);
  }

  float minWidth = min(pixelSize, .5);
  float baseWidth = clamp(u_strokeWidth, minWidth, 1. - minWidth);
  float taper = clamp(u_strokeTaper, -1., 1.);
  float taperFactor = 1. - max(taper, 0.) * l - max(-taper, 0.) * (1. - l);
  float taperCut = .5 * minWidth / max(baseWidth, 1e-5);
  float taperPixel = max(fwidth(taperFactor), 1e-5);
  float taperSoftness = abs(taper) * u_softness;
  float taperEnd = clamp((taperFactor - taperCut + .5 * taperPixel) / (taperPixel + taperSoftness), 0., 1.);
  taperEnd = mix(taperEnd, taperEnd * taperEnd * (3. - 2. * taperEnd), taperSoftness / (taperSoftness + taperPixel));
  float strokeWidth = min(max(baseWidth * taperFactor, minWidth), 1.);
  float width = 1. - strokeWidth;

  float edge = clamp((shape - width + pixelSize + softness) / (2. * (pixelSize + softness)), 0., 1.);
  float res = mix(edge, edge * edge * (3. - 2. * edge), softness / (softness + pixelSize));
  res *= taperEnd;
  res = mix(res, 1., clamp(1. - width / max(pixelSize, 1e-4), 0., 1.));
  res = mix(res, clamp(u_strokeWidth, 0., 1.) * clamp(taperFactor, 0., 1.), smoothstep(.3, .7, fw));

  vec3 fgColor = u_colorFront.rgb * u_colorFront.a;
  float fgOpacity = u_colorFront.a;
  vec3 bgColor = u_colorBack.rgb * u_colorBack.a;
  float bgOpacity = u_colorBack.a;

  vec3 color = fgColor * res;
  float opacity = fgOpacity * res;

  vec3 colorLinear = pow(u_colorFront.rgb, vec3(2.2)) * opacity + pow(u_colorBack.rgb, vec3(2.2)) * bgOpacity * (1. - opacity);

  color += bgColor * (1. - opacity);
  opacity += bgOpacity * (1. - opacity);

  colorLinear = pow(colorLinear / max(opacity, 1e-4), vec3(1. / 2.2)) * opacity;
  color = mix(color, colorLinear, pixelSize / (pixelSize + softness));

  ${Se}

  fragColor = vec4(color, opacity);
}
`;var Ci={maxColorCount:10},Ws=`#version 300 es
precision mediump float;

uniform float u_time;

uniform vec4 u_colorBack;
uniform vec4 u_colors[${Ci.maxColorCount}];
uniform float u_colorsCount;
uniform float u_bandCount;
uniform float u_twist;
uniform float u_center;
uniform float u_proportion;
uniform float u_softness;
uniform float u_noise;
uniform float u_noiseFrequency;

in vec2 v_objectUV;

out vec4 fragColor;

${R}
${bt}
${oe}

void main() {
  vec2 shape_uv = v_objectUV;

  float l = length(shape_uv);
  l = max(1e-4, l);

  float t = u_time;

  float angle = ceil(u_bandCount) * atan(shape_uv.y, shape_uv.x) + t;
  float angle_norm = angle / TWO_PI;

  float twist = 3. * max(u_twist, 0.);
  float twistPow = min(pow(l, -twist), 1e4);
  float offset = twistPow + angle_norm;
  float offsetAA = fwidth(twistPow) + min(fwidth(angle_norm), fwidth(fract(angle_norm + .5)));

  float shape = fract(offset);
  shape = 1. - abs(2. * shape - 1.);
  if (u_noise > 0.) {
    shape += u_noise * snoise(15. * pow(u_noiseFrequency, 2.) * shape_uv);
  }

  float midPow = pow(l, twist);
  float mid = smoothstep(.2, .2 + max(.8 * u_center, fwidth(midPow)), midPow);
  shape = mix(0., shape, mid);
  shape = max(shape, 0.);
  float shapeAA = max(2. * offsetAA * mid, fwidth(shape));

  float proportion = clamp(u_proportion, 0., 1.);
  float exponent = mix(.25, 1., proportion * 2.);
  exponent = mix(exponent, 10., max(0., proportion * 2. - 1.));
  float lift = clamp(-u_proportion, 0., 1.);
  float shapeScale = (1. - lift) * clamp(2. - u_proportion, 0., 1.);
  float aa = clamp(u_colorsCount * exponent * pow(max(shape, 1e-3), exponent - 1.) * shapeAA * shapeScale, 1e-4, 1.);
  shape = lift + shapeScale * pow(shape, exponent);

  float mixer = shape * u_colorsCount;
  vec4 gradient = u_colors[0];
  gradient.rgb *= gradient.a;

  float outerShape = 0.;
  for (int i = 1; i < ${Ci.maxColorCount+1}; i++) {
    if (i > int(u_colorsCount)) break;

    float m = clamp(mixer - float(i - 1), 0., 1.);
    m = smoothstep(.5 - .5 * u_softness - aa, .5 + .5 * u_softness + aa, m);

    if (i == 1) {
      outerShape = m;
    }

    vec4 c = u_colors[i - 1];
    c.rgb *= c.a;
    gradient = mix(gradient, c, m);
  }

  float midAA = .1 * fwidth(twistPow);
  float outerMid = smoothstep(.2, .2 + midAA, midPow);
  outerShape = mix(0., outerShape, outerMid);

  vec3 color = gradient.rgb * outerShape;
  float opacity = gradient.a * outerShape;

  vec3 bgColor = u_colorBack.rgb * u_colorBack.a;
  color = color + bgColor * (1.0 - opacity);
  opacity = opacity + u_colorBack.a * (1.0 - opacity);

  ${Se}

  fragColor = vec4(color, opacity);
}
`;var Js=`#version 300 es
precision mediump float;

uniform float u_time;

uniform vec2 u_resolution;
uniform float u_pixelRatio;
uniform float u_originX;
uniform float u_originY;
uniform float u_worldWidth;
uniform float u_worldHeight;
uniform float u_fit;
uniform float u_scale;
uniform float u_rotation;
uniform float u_offsetX;
uniform float u_offsetY;

uniform float u_pxSize;
uniform vec4 u_colorBack;
uniform vec4 u_colorFront;
uniform float u_shape;
uniform float u_type;

out vec4 fragColor;

${bt}
${R}
${Ja}
${ke}

float getSimplexNoise(vec2 uv, float t) {
  float noise = .5 * snoise(uv - vec2(0., .3 * t));
  noise += .5 * snoise(2. * uv + vec2(0., .32 * t));

  return noise;
}

const int bayer2x2[4] = int[4](0, 2, 3, 1);
const int bayer4x4[16] = int[16](
0, 8, 2, 10,
12, 4, 14, 6,
3, 11, 1, 9,
15, 7, 13, 5
);

const int bayer8x8[64] = int[64](
0, 32, 8, 40, 2, 34, 10, 42,
48, 16, 56, 24, 50, 18, 58, 26,
12, 44, 4, 36, 14, 46, 6, 38,
60, 28, 52, 20, 62, 30, 54, 22,
3, 35, 11, 43, 1, 33, 9, 41,
51, 19, 59, 27, 49, 17, 57, 25,
15, 47, 7, 39, 13, 45, 5, 37,
63, 31, 55, 23, 61, 29, 53, 21
);

float getBayerValue(vec2 uv, int size) {
  ivec2 pos = ivec2(fract(uv / float(size)) * float(size));
  int index = pos.y * size + pos.x;

  if (size == 2) {
    return float(bayer2x2[index]) / 4.0;
  } else if (size == 4) {
    return float(bayer4x4[index]) / 16.0;
  } else if (size == 8) {
    return float(bayer8x8[index]) / 64.0;
  }
  return 0.0;
}


void main() {
  float t = .5 * u_time;

  float pxSize = u_pxSize * u_pixelRatio;
  vec2 pxSizeUV = gl_FragCoord.xy - .5 * u_resolution;
  pxSizeUV /= pxSize;
  vec2 canvasPixelizedUV = (floor(pxSizeUV) + .5) * pxSize;
  vec2 normalizedUV = canvasPixelizedUV / u_resolution;

  vec2 ditheringNoiseUV = canvasPixelizedUV;
  vec2 shapeUV = normalizedUV;

  vec2 boxOrigin = vec2(.5 - u_originX, u_originY - .5);
  vec2 givenBoxSize = vec2(u_worldWidth, u_worldHeight);
  givenBoxSize = max(givenBoxSize, vec2(1.)) * u_pixelRatio;
  float r = u_rotation * PI / 180.;
  mat2 graphicRotation = mat2(cos(r), sin(r), -sin(r), cos(r));
  vec2 graphicOffset = vec2(-u_offsetX, u_offsetY);

  float patternBoxRatio = givenBoxSize.x / givenBoxSize.y;
  vec2 boxSize = vec2(
  (u_worldWidth == 0.) ? u_resolution.x : givenBoxSize.x,
  (u_worldHeight == 0.) ? u_resolution.y : givenBoxSize.y
  );

  if (u_shape > 3.5) {
    vec2 objectBoxSize = vec2(0.);
    // fit = none
    objectBoxSize.x = min(boxSize.x, boxSize.y);
    if (u_fit == 1.) { // fit = contain
      objectBoxSize.x = min(u_resolution.x, u_resolution.y);
    } else if (u_fit == 2.) { // fit = cover
      objectBoxSize.x = max(u_resolution.x, u_resolution.y);
    }
    objectBoxSize.y = objectBoxSize.x;
    vec2 objectWorldScale = u_resolution.xy / objectBoxSize;

    shapeUV *= objectWorldScale;
    shapeUV += boxOrigin * (objectWorldScale - 1.);
    shapeUV += vec2(-u_offsetX, u_offsetY);
    shapeUV /= u_scale;
    shapeUV = graphicRotation * shapeUV;
  } else {
    vec2 patternBoxSize = vec2(0.);
    // fit = none
    patternBoxSize.x = patternBoxRatio * min(boxSize.x / patternBoxRatio, boxSize.y);
    float patternWorldNoFitBoxWidth = patternBoxSize.x;
    if (u_fit == 1.) { // fit = contain
      patternBoxSize.x = patternBoxRatio * min(u_resolution.x / patternBoxRatio, u_resolution.y);
    } else if (u_fit == 2.) { // fit = cover
      patternBoxSize.x = patternBoxRatio * max(u_resolution.x / patternBoxRatio, u_resolution.y);
    }
    patternBoxSize.y = patternBoxSize.x / patternBoxRatio;
    vec2 patternWorldScale = u_resolution.xy / patternBoxSize;

    shapeUV += vec2(-u_offsetX, u_offsetY) / patternWorldScale;
    shapeUV += boxOrigin;
    shapeUV -= boxOrigin / patternWorldScale;
    shapeUV *= u_resolution.xy;
    shapeUV /= u_pixelRatio;
    if (u_fit > 0.) {
      shapeUV *= (patternWorldNoFitBoxWidth / patternBoxSize.x);
    }
    shapeUV /= u_scale;
    shapeUV = graphicRotation * shapeUV;
    shapeUV += boxOrigin / patternWorldScale;
    shapeUV -= boxOrigin;
    shapeUV += .5;
  }

  float shape = 0.;
  if (u_shape < 1.5) {
    // Simplex noise
    shapeUV *= .001;

    shape = 0.5 + 0.5 * getSimplexNoise(shapeUV, t);
    shape = smoothstep(0.3, 0.9, shape);

  } else if (u_shape < 2.5) {
    // Warp
    shapeUV *= .003;

    for (float i = 1.0; i < 6.0; i++) {
      shapeUV.x += 0.6 / i * cos(i * 2.5 * shapeUV.y + t);
      shapeUV.y += 0.6 / i * cos(i * 1.5 * shapeUV.x + t);
    }

    shape = .15 / max(0.001, abs(sin(t - shapeUV.y - shapeUV.x)));
    shape = smoothstep(0.02, 1., shape);

  } else if (u_shape < 3.5) {
    // Dots
    shapeUV *= .05;

    float stripeIdx = floor(2. * shapeUV.x / TWO_PI);
    float rand = hash11(stripeIdx * 10.);
    rand = sign(rand - .5) * pow(.1 + abs(rand), .4);
    shape = sin(shapeUV.x) * cos(shapeUV.y - 5. * rand * t);
    shape = pow(abs(shape), 6.);

  } else if (u_shape < 4.5) {
    // Sine wave
    shapeUV *= 4.;

    float wave = cos(.5 * shapeUV.x - 2. * t) * sin(1.5 * shapeUV.x + t) * (.75 + .25 * cos(3. * t));
    shape = 1. - smoothstep(-1., 1., shapeUV.y + wave);

  } else if (u_shape < 5.5) {
    // Ripple

    float dist = length(shapeUV);
    float waves = sin(pow(dist, 1.7) * 7. - 3. * t) * .5 + .5;
    shape = waves;

  } else if (u_shape < 6.5) {
    // Swirl

    float l = length(shapeUV);
    float angle = 6. * atan(shapeUV.y, shapeUV.x) + 4. * t;
    float twist = 1.2;
    float offset = 1. / pow(max(l, 1e-6), twist) + angle / TWO_PI;
    float mid = smoothstep(0., 1., pow(l, twist));
    shape = mix(0., fract(offset), mid);

  } else {
    // Sphere
    shapeUV *= 2.;

    float d = 1. - pow(length(shapeUV), 2.);
    vec3 pos = vec3(shapeUV, sqrt(max(0., d)));
    vec3 lightPos = normalize(vec3(cos(1.5 * t), .8, sin(1.25 * t)));
    shape = .5 + .5 * dot(lightPos, pos);
    shape *= step(0., d);
  }


  int type = int(floor(u_type));
  float dithering = 0.0;

  switch (type) {
    case 1: {
      dithering = step(hash21(ditheringNoiseUV), shape);
    } break;
    case 2:
    dithering = getBayerValue(pxSizeUV, 2);
    break;
    case 3:
    dithering = getBayerValue(pxSizeUV, 4);
    break;
    default :
    dithering = getBayerValue(pxSizeUV, 8);
    break;
  }

  dithering -= .5;
  float res = step(.5, shape + dithering);

  vec3 fgColor = u_colorFront.rgb * u_colorFront.a;
  float fgOpacity = u_colorFront.a;
  vec3 bgColor = u_colorBack.rgb * u_colorBack.a;
  float bgOpacity = u_colorBack.a;

  vec3 color = fgColor * res;
  float opacity = fgOpacity * res;

  color += bgColor * (1. - opacity);
  opacity += bgOpacity * (1. - opacity);

  fragColor = vec4(color, opacity);
}
`,$s={simplex:1,warp:2,dots:3,wave:4,ripple:5,swirl:6,sphere:7},wi={random:1,"2x2":2,"4x4":3,"8x8":4};var Bi={maxColorCount:7},eu=`#version 300 es
precision lowp float;

uniform mediump float u_time;
uniform mediump vec2 u_resolution;
uniform mediump float u_pixelRatio;

uniform sampler2D u_noiseTexture;

uniform vec4 u_colorBack;
uniform vec4 u_colors[${Bi.maxColorCount}];
uniform float u_colorsCount;
uniform float u_softness;
uniform float u_intensity;
uniform float u_noise;
uniform float u_shape;

uniform mediump float u_worldWidth;
uniform mediump float u_worldHeight;
uniform mediump float u_fit;

uniform mediump float u_scale;
uniform mediump float u_rotation;
uniform mediump float u_offsetX;
uniform mediump float u_offsetY;

in vec2 v_objectUV;
in vec2 v_patternUV;
in vec2 v_objectBoxSize;
in vec2 v_patternBoxSize;

out vec4 fragColor;

${R}
${bt}
${oe}
${va}

float valueNoiseR(vec2 st) {
  vec2 i = floor(st);
  vec2 f = fract(st);
  float a = randomR(i);
  float b = randomR(i + vec2(1.0, 0.0));
  float c = randomR(i + vec2(0.0, 1.0));
  float d = randomR(i + vec2(1.0, 1.0));
  vec2 u = f * f * (3.0 - 2.0 * f);
  float x1 = mix(a, b, u.x);
  float x2 = mix(c, d, u.x);
  return mix(x1, x2, u.y);
}
vec4 fbmR(vec2 n0, vec2 n1, vec2 n2, vec2 n3) {
  float amplitude = 0.2;
  vec4 total = vec4(0.);
  for (int i = 0; i < 3; i++) {
    n0 = rotate(n0, 0.3);
    n1 = rotate(n1, 0.3);
    n2 = rotate(n2, 0.3);
    n3 = rotate(n3, 0.3);
    total.x += valueNoiseR(n0) * amplitude;
    total.y += valueNoiseR(n1) * amplitude;
    total.z += valueNoiseR(n2) * amplitude;
    total.z += valueNoiseR(n3) * amplitude;
    n0 *= 1.99;
    n1 *= 1.99;
    n2 *= 1.99;
    n3 *= 1.99;
    amplitude *= 0.6;
  }
  return total;
}

${Ja}

vec2 truchet(vec2 uv, float idx){
  idx = fract(((idx - .5) * 2.));
  if (idx > 0.75) {
    uv = vec2(1.0) - uv;
  } else if (idx > 0.5) {
    uv = vec2(1.0 - uv.x, uv.y);
  } else if (idx > 0.25) {
    uv = 1.0 - vec2(1.0 - uv.x, uv.y);
  }
  return uv;
}

void main() {

  const float firstFrameOffset = 7.;
  float t = .1 * (u_time + firstFrameOffset);

  vec2 shape_uv = vec2(0.);
  vec2 grain_uv = vec2(0.);

  float r = u_rotation * PI / 180.;
  float cr = cos(r);
  float sr = sin(r);
  mat2 graphicRotation = mat2(cr, sr, -sr, cr);
  vec2 graphicOffset = vec2(-u_offsetX, u_offsetY);

  if (u_shape > 3.5) {
    shape_uv = v_objectUV;
    grain_uv = shape_uv;

    // apply inverse transform to grain_uv so it respects the originXY
    grain_uv = transpose(graphicRotation) * grain_uv;
    grain_uv *= u_scale;
    grain_uv -= graphicOffset;
    grain_uv *= v_objectBoxSize;
    grain_uv *= .7;
  } else {
    shape_uv = .5 * v_patternUV;
    grain_uv = 100. * v_patternUV;

    // apply inverse transform to grain_uv so it respects the originXY
    grain_uv = transpose(graphicRotation) * grain_uv;
    grain_uv *= u_scale;
    if (u_fit > 0.) {
      vec2 givenBoxSize = vec2(u_worldWidth, u_worldHeight);
      givenBoxSize = max(givenBoxSize, vec2(1.)) * u_pixelRatio;
      float patternBoxRatio = givenBoxSize.x / givenBoxSize.y;
      vec2 patternBoxGivenSize = vec2(
      (u_worldWidth == 0.) ? u_resolution.x : givenBoxSize.x,
      (u_worldHeight == 0.) ? u_resolution.y : givenBoxSize.y
      );
      patternBoxRatio = patternBoxGivenSize.x / patternBoxGivenSize.y;
      float patternBoxNoFitBoxWidth = patternBoxRatio * min(patternBoxGivenSize.x / patternBoxRatio, patternBoxGivenSize.y);
      grain_uv /= (patternBoxNoFitBoxWidth / v_patternBoxSize.x);
    }
    vec2 patternBoxScale = u_resolution.xy / v_patternBoxSize;
    grain_uv -= graphicOffset / patternBoxScale;
    grain_uv *= 1.6;
  }


  float shape = 0.;

  if (u_shape < 1.5) {
    // Sine wave

    float wave = cos(.5 * shape_uv.x - 4. * t) * sin(1.5 * shape_uv.x + 2. * t) * (.75 + .25 * cos(6. * t));
    shape = 1. - smoothstep(-1., 1., shape_uv.y + wave);

  } else if (u_shape < 2.5) {
    // Grid (dots)

    float stripeIdx = floor(2. * shape_uv.x / TWO_PI);
    float rand = hash11(stripeIdx * 100.);
    rand = sign(rand - .5) * pow(4. * abs(rand), .3);
    shape = sin(shape_uv.x) * cos(shape_uv.y - 5. * rand * t);
    shape = pow(abs(shape), 4.);

  } else if (u_shape < 3.5) {
    // Truchet pattern

    float n2 = valueNoiseR(shape_uv * .4 - 3.75 * t);
    shape_uv.x += 10.;
    shape_uv *= .6;

    vec2 tile = truchet(fract(shape_uv), randomR(floor(shape_uv)));

    float distance1 = length(tile);
    float distance2 = length(tile - vec2(1.));

    n2 -= .5;
    n2 *= .1;
    shape = smoothstep(.2, .55, distance1 + n2) * (1. - smoothstep(.45, .8, distance1 - n2));
    shape += smoothstep(.2, .55, distance2 + n2) * (1. - smoothstep(.45, .8, distance2 - n2));

    shape = pow(shape, 1.5);

  } else if (u_shape < 4.5) {
    // Corners

    shape_uv *= .6;
    vec2 outer = vec2(.5);

    vec2 bl = smoothstep(vec2(0.), outer, shape_uv + vec2(.1 + .1 * sin(3. * t), .2 - .1 * sin(5.25 * t)));
    vec2 tr = smoothstep(vec2(0.), outer, 1. - shape_uv);
    shape = 1. - bl.x * bl.y * tr.x * tr.y;

    shape_uv = -shape_uv;
    bl = smoothstep(vec2(0.), outer, shape_uv + vec2(.1 + .1 * sin(3. * t), .2 - .1 * cos(5.25 * t)));
    tr = smoothstep(vec2(0.), outer, 1. - shape_uv);
    shape -= bl.x * bl.y * tr.x * tr.y;

    shape = 1. - smoothstep(0., 1., shape);

  } else if (u_shape < 5.5) {
    // Ripple

    shape_uv *= 2.;
    float dist = length(.4 * shape_uv);
    float waves = sin(pow(dist, 1.2) * 5. - 3. * t) * .5 + .5;
    shape = waves;

  } else if (u_shape < 6.5) {
    // Blob

    t *= 2.;

    vec2 f1_traj = .25 * vec2(1.3 * sin(t), .2 + 1.3 * cos(.6 * t + 4.));
    vec2 f2_traj = .2 * vec2(1.2 * sin(-t), 1.3 * sin(1.6 * t));
    vec2 f3_traj = .25 * vec2(1.7 * cos(-.6 * t), cos(-1.6 * t));
    vec2 f4_traj = .3 * vec2(1.4 * cos(.8 * t), 1.2 * sin(-.6 * t - 3.));

    shape = .5 * pow(1. - clamp(0., 1., length(shape_uv + f1_traj)), 5.);
    shape += .5 * pow(1. - clamp(0., 1., length(shape_uv + f2_traj)), 5.);
    shape += .5 * pow(1. - clamp(0., 1., length(shape_uv + f3_traj)), 5.);
    shape += .5 * pow(1. - clamp(0., 1., length(shape_uv + f4_traj)), 5.);

    shape = smoothstep(.0, .9, shape);
    float edge = smoothstep(.25, .3, shape);
    shape = mix(.0, shape, edge);

  } else {
    // Sphere

    shape_uv *= 2.;
    float d = 1. - pow(length(shape_uv), 2.);
    vec3 pos = vec3(shape_uv, sqrt(max(d, 0.)));
    vec3 lightPos = normalize(vec3(cos(1.5 * t), .8, sin(1.25 * t)));
    shape = .5 + .5 * dot(lightPos, pos);
    shape *= step(0., d);
  }

  float baseNoise = snoise(grain_uv * .5);
  vec4 fbmVals = fbmR(
  .002 * grain_uv + 10.,
  .003 * grain_uv,
  .001 * grain_uv,
  rotate(.4 * grain_uv, 2.)
  );
  float grainDist = baseNoise * snoise(grain_uv * .2) - fbmVals.x - fbmVals.y;
  float rawNoise = .75 * baseNoise - fbmVals.w - fbmVals.z;
  float noise = clamp(rawNoise, 0., 1.);

  shape += u_intensity * 2. / u_colorsCount * (grainDist + .5);
  shape += u_noise * 10. / u_colorsCount * noise;

  float aa = fwidth(shape);

  shape = clamp(shape - .5 / u_colorsCount, 0., 1.);
  float totalShape = smoothstep(0., u_softness + 2. * aa, clamp(shape * u_colorsCount, 0., 1.));
  float mixer = shape * (u_colorsCount - 1.);

  int cntStop = int(u_colorsCount) - 1;
  vec4 gradient = u_colors[0];
  gradient.rgb *= gradient.a;
  for (int i = 1; i < ${Bi.maxColorCount}; i++) {
    if (i > cntStop) break;

    float localT = clamp(mixer - float(i - 1), 0., 1.);
    localT = smoothstep(.5 - .5 * u_softness - aa, .5 + .5 * u_softness + aa, localT);

    vec4 c = u_colors[i];
    c.rgb *= c.a;
    gradient = mix(gradient, c, localT);
  }

  vec3 color = gradient.rgb * totalShape;
  float opacity = gradient.a * totalShape;

  vec3 bgColor = u_colorBack.rgb * u_colorBack.a;
  color = color + bgColor * (1.0 - opacity);
  opacity = opacity + u_colorBack.a * (1.0 - opacity);

  fragColor = vec4(color, opacity);
}
`,tu={wave:1,dots:2,truchet:3,corners:4,ripple:5,blob:6,sphere:7};var dl={maxColorCount:5,maxSpots:4},au=`#version 300 es
precision lowp float;

uniform float u_time;

uniform vec4 u_colorBack;
uniform vec4 u_colors[${dl.maxColorCount}];
uniform float u_colorsCount;
uniform float u_roundness;
uniform float u_thickness;
uniform float u_marginLeft;
uniform float u_marginRight;
uniform float u_marginTop;
uniform float u_marginBottom;
uniform float u_aspectRatio;
uniform float u_softness;
uniform float u_intensity;
uniform float u_bloom;
uniform float u_spotSize;
uniform float u_spots;
uniform float u_pulse;
uniform float u_smoke;
uniform float u_smokeSize;

uniform sampler2D u_noiseTexture;

in vec2 v_responsiveUV;
in vec2 v_responsiveBoxGivenSize;
in vec2 v_patternUV;

out vec4 fragColor;

${R}

float beat(float time) {
  float first = pow(abs(sin(time * TWO_PI)), 10.);
  float second = pow(abs(sin((time - .15) * TWO_PI)), 10.);

  return clamp(first + 0.6 * second, 0.0, 1.0);
}

float sst(float edge0, float edge1, float x) {
  return smoothstep(edge0, edge1, x);
}

float roundedBox(vec2 uv, vec2 halfSize, float distance, float cornerDistance, float thickness, float softness) {
  float borderDistance = abs(distance);
  float aa = 2. * fwidth(distance);
  float border = 1. - sst(min(mix(thickness, -thickness, softness), thickness + aa), max(mix(thickness, -thickness, softness), thickness + aa), borderDistance);
  float cornerFadeCircles = 0.;
  cornerFadeCircles = mix(1., cornerFadeCircles, sst(0., 1., length((uv + halfSize) / thickness)));
  cornerFadeCircles = mix(1., cornerFadeCircles, sst(0., 1., length((uv - vec2(-halfSize.x, halfSize.y)) / thickness)));
  cornerFadeCircles = mix(1., cornerFadeCircles, sst(0., 1., length((uv - vec2(halfSize.x, -halfSize.y)) / thickness)));
  cornerFadeCircles = mix(1., cornerFadeCircles, sst(0., 1., length((uv - halfSize) / thickness)));
  aa = fwidth(cornerDistance);
  float cornerFade = sst(0., mix(aa, thickness, softness), cornerDistance);
  cornerFade *= cornerFadeCircles;
  border += cornerFade;
  return border;
}

${fl}

float randomG(vec2 p) {
  vec2 uv = floor(p) / 100. + .5;
  return texture(u_noiseTexture, fract(uv)).g;
}
float valueNoise(vec2 st) {
  vec2 i = floor(st);
  vec2 f = fract(st);
  float a = randomG(i);
  float b = randomG(i + vec2(1.0, 0.0));
  float c = randomG(i + vec2(0.0, 1.0));
  float d = randomG(i + vec2(1.0, 1.0));
  vec2 u = f * f * (3.0 - 2.0 * f);
  float x1 = mix(a, b, u.x);
  float x2 = mix(c, d, u.x);
  return mix(x1, x2, u.y);
}

void main() {
  const float firstFrameOffset = 109.;
  float t = 1.2 * (u_time + firstFrameOffset);

  vec2 borderUV = v_responsiveUV;
  float pulse = u_pulse * beat(.18 * u_time);

  float canvasRatio = v_responsiveBoxGivenSize.x / v_responsiveBoxGivenSize.y;
  vec2 halfSize = vec2(.5);
  borderUV.x *= max(canvasRatio, 1.);
  borderUV.y /= min(canvasRatio, 1.);
  halfSize.x *= max(canvasRatio, 1.);
  halfSize.y /= min(canvasRatio, 1.);

  float mL = u_marginLeft;
  float mR = u_marginRight;
  float mT = u_marginTop;
  float mB = u_marginBottom;
  float mX = mL + mR;
  float mY = mT + mB;

  if (u_aspectRatio > 0.) {
    float shapeRatio = canvasRatio * (1. - mX) / max(1. - mY, 1e-6);
    float freeX = shapeRatio > 1. ? (1. - mX) * (1. - 1. / max(abs(shapeRatio), 1e-6)) : 0.;
    float freeY = shapeRatio < 1. ? (1. - mY) * (1. - shapeRatio) : 0.;
    mL += freeX * 0.5;
    mR += freeX * 0.5;
    mT += freeY * 0.5;
    mB += freeY * 0.5;
    mX = mL + mR;
    mY = mT + mB;
  }

  float thickness = .5 * u_thickness * min(halfSize.x, halfSize.y);

  halfSize.x *= (1. - mX);
  halfSize.y *= (1. - mY);

  vec2 centerShift = vec2(
  (mL - mR) * max(canvasRatio, 1.) * 0.5,
  (mB - mT) / min(canvasRatio, 1.) * 0.5
  );

  borderUV -= centerShift;
  halfSize -= mix(thickness, 0., u_softness);

  float radius = mix(0., min(halfSize.x, halfSize.y), u_roundness);
  vec2 d = abs(borderUV) - halfSize + radius;
  float outsideDistance = length(max(d, .0001)) - radius;
  float insideDistance = min(max(d.x, d.y), .0001);
  float cornerDistance = abs(min(max(d.x, d.y) - .45 * radius, .0));
  float distance = outsideDistance + insideDistance;

  float borderThickness = mix(thickness, 3. * thickness, u_softness);
  float border = roundedBox(borderUV, halfSize, distance, cornerDistance, borderThickness, u_softness);
  border = pow(border, 1. + u_softness);

  vec2 smokeUV = .3 * u_smokeSize * v_patternUV;
  float smoke = clamp(3. * valueNoise(2.7 * smokeUV + .5 * t), 0., 1.);
  smoke -= valueNoise(3.4 * smokeUV - .5 * t);
  float smokeThickness = thickness + .2;
  smokeThickness = min(.4, max(smokeThickness, .1));
  smoke *= roundedBox(borderUV, halfSize, distance, cornerDistance, smokeThickness, 1.);
  smoke = 30. * smoke * smoke;
  smoke *= mix(0., .5, pow(u_smoke, 2.));
  smoke *= mix(1., pulse, u_pulse);
  smoke = clamp(smoke, 0., 1.);
  border += smoke;

  border = clamp(border, 0., 1.);

  vec3 blendColor = vec3(0.);
  float blendAlpha = 0.;
  vec3 addColor = vec3(0.);
  float addAlpha = 0.;

  float bloom = 4. * u_bloom;
  float intensity = 1. + (1. + 4. * u_softness) * u_intensity;

  float angle = atan(borderUV.y, borderUV.x) / TWO_PI;

  float spotShrink = clamp(1. + u_spotSize, 0., 1.);
  float spotGrow = max(u_spotSize, 0.);
  spotGrow = .6 * spotGrow * spotGrow;

  for (int colorIdx = 0; colorIdx < ${dl.maxColorCount}; colorIdx++) {
    if (colorIdx >= int(u_colorsCount)) break;
    float colorIdxF = float(colorIdx);

    vec3 c = u_colors[colorIdx].rgb * u_colors[colorIdx].a;
    float a = u_colors[colorIdx].a;

    for (int spotIdx = 0; spotIdx < ${dl.maxSpots}; spotIdx++) {
      if (spotIdx >= int(u_spots)) break;
      float spotIdxF = float(spotIdx);

      vec2 randVal = randomGB(vec2(spotIdxF * 10. + 2., 40. + colorIdxF));

      float time = (.1 + .15 * abs(sin(spotIdxF * (2. + colorIdxF)) * cos(spotIdxF * (2. + 2.5 * colorIdxF)))) * t + randVal.x * 3.;
      time *= mix(1., -1., step(.5, randVal.y));

      float mask = .5 + .5 * mix(
      sin(t + spotIdxF * (5. - 1.5 * colorIdxF)),
      cos(t + spotIdxF * (3. + 1.3 * colorIdxF)),
      step(mod(colorIdxF, 2.), .5)
      );

      float p = clamp(2. * u_pulse - randVal.x, 0., 1.);
      mask = mix(mask, pulse, p);

      float atg1 = fract(angle + time);
      float spotSize = (.05 + .05 * randVal.x) * spotShrink + spotGrow;
      spotSize = max(mix(spotSize, .1, p), 1e-3);
      float sector = sst(.5 - spotSize, .5, atg1) * (1. - sst(.5, .5 + spotSize, atg1));
      sector *= spotShrink;

      sector *= mask;
      sector *= border;
      sector *= intensity;
      sector = clamp(sector, 0., 1.);

      vec3 srcColor = c * sector;
      float srcAlpha = a * sector;

      blendColor += ((1. - blendAlpha) * srcColor);
      blendAlpha = blendAlpha + (1. - blendAlpha) * srcAlpha;
      addColor += srcColor;
      addAlpha += srcAlpha;
    }
  }

  vec3 accumColor = mix(blendColor, addColor, bloom);
  float accumAlpha = mix(blendAlpha, addAlpha, bloom);
  accumAlpha = clamp(accumAlpha, 0., 1.);

  vec3 bgColor = u_colorBack.rgb * u_colorBack.a;
  vec3 color = accumColor + (1. - accumAlpha) * bgColor;
  float opacity = accumAlpha + (1. - accumAlpha) * u_colorBack.a;

  ${Se}

  fragColor = vec4(color, opacity);
}`,ou={auto:0,square:1};var pl={maxColorCount:7},lu=`#version 300 es
precision lowp float;

uniform float u_time;
uniform mediump float u_scale;

uniform vec4 u_colors[${pl.maxColorCount}];
uniform float u_colorsCount;
uniform vec4 u_colorBack;
uniform float u_density;
uniform float u_angle1;
uniform float u_angle2;
uniform float u_length;
uniform bool u_edges;
uniform float u_blur;
uniform float u_fadeIn;
uniform float u_fadeOut;
uniform float u_gradient;

in vec2 v_objectUV;

out vec4 fragColor;

${R}

const float zLimit = .5;

vec3 getPanel(float angle, vec2 uv, vec2 uvPx, float invLength, float aa) {
  float sinA = sin(angle);
  float cosA = cos(angle);

  float denom = sinA - uv.y * cosA;
  if (abs(denom) < 1e-4) return vec3(0.);

  float z = uv.y / denom;

  if (z <= 0. || z > zLimit) return vec3(0.);

  float zRatio = z / zLimit;
  float panelMap = 1. - zRatio;
  float x = uv.x * (cosA * z + 1.) * invLength;

  float zOffset = zRatio - .5;
  float left = -.5 + zOffset * u_angle1;
  float right = .5 - zOffset * u_angle2;
  float invDenom = 1. / denom;
  float dzRatio = sinA * invDenom * invDenom / zLimit;
  float dxdx = (cosA * z + 1.) * invLength;
  float dxdy = uv.x * cosA * dzRatio * zLimit * invLength;
  float aaLeft = max(aa, dot(abs(vec2(dxdx, dxdy - u_angle1 * dzRatio)), uvPx));
  float aaRight = max(aa, dot(abs(vec2(dxdx, dxdy + u_angle2 * dzRatio)), uvPx));
  float blur = 2. * panelMap * u_blur;
  float blurLeft = aaLeft + blur;
  float blurRight = aaRight + blur;

  float leftEdge1 = left - blurLeft;
  float leftEdge2 = left + .25 * blurLeft;
  float rightEdge1 = right - .25 * blurRight;
  float rightEdge2 = right + blurRight;

  float panel = smoothstep(leftEdge1, leftEdge2, x) * (1.0 - smoothstep(rightEdge1, rightEdge2, x));
  float mapPx = abs(dzRatio) * uvPx.y;
  panel *= mix(0., panel, smoothstep(0., max(.01 / u_scale, mapPx), panelMap));

  float midScreen = abs(sinA);
  if (u_edges == true) {
    panelMap = mix(.99, panelMap, panel * clamp(panelMap / max(.15 * (1. - pow(midScreen, .1)), 1e-4), 0.0, 1.0));
  } else if (midScreen < .07) {
    panel *= midScreen / .07;
  }

  return vec3(panel, panelMap, mapPx);
}

vec4 blendColor(vec4 colorA, float panelMask, float panelMap, float mapPx) {
  float fade = 1. - smoothstep(min(.97 - .97 * u_fadeIn, 1. - mapPx), 1., panelMap);

  fade *= smoothstep(-.2 * (1. - u_fadeOut), u_fadeOut, panelMap);

  vec3 blendedRGB = mix(vec3(0.), colorA.rgb, fade);
  float blendedAlpha = mix(0., colorA.a, fade);

  return vec4(blendedRGB, blendedAlpha) * panelMask;
}

void main() {
  vec2 uv = v_objectUV;
  uv *= 1.25;

  float t = .02 * u_time;
  t = fract(t);
  bool reverseTime = (t < 0.5);

  vec3 color = vec3(0.);
  float opacity = 0.;

  float aa = .005 / u_scale;
  vec2 uvPx = fwidth(uv);
  int colorsCount = int(u_colorsCount);

  vec4 premultipliedColors[${pl.maxColorCount}];
  for (int i = 0; i < ${pl.maxColorCount}; i++) {
    if (i >= colorsCount) break;
    vec4 c = u_colors[i];
    c.rgb *= c.a;
    premultipliedColors[i] = c;
  }

  float invLength = 1.5 / max(u_length, .001);

  float totalColorWeight = 0.;
  int panelsNumber = 12;

  float densityNormalizer = 1.;
  if (colorsCount == 4) {
    panelsNumber = 16;
    densityNormalizer = 1.34;
  } else if (colorsCount == 5) {
    panelsNumber = 20;
    densityNormalizer = 1.67;
  } else if (colorsCount == 7) {
    panelsNumber = 14;
    densityNormalizer = 1.17;
  }

  float fPanelsNumber = float(panelsNumber);

  float totalPanelsShape = 0.;
  float panelGrad = 1. - clamp(u_gradient, 0., 1.);

  for (int set = 0; set < 2; set++) {
    bool isForward = (set == 0 && !reverseTime) || (set == 1 && reverseTime);
    if (!isForward) continue;

    for (int i = 0; i <= 20; i++) {
      if (i >= panelsNumber) break;

      int idx = panelsNumber - 1 - i;

      float offset = float(idx) / fPanelsNumber;
      if (set == 1) {
        offset += .5;
      }

      float densityFract = densityNormalizer * fract(t + offset);
      float angleNorm = densityFract / u_density;
      if (densityFract >= .5 || angleNorm >= .3) continue;

      float smoothDensity = clamp((.5 - densityFract) / .1, 0., 1.) * clamp(densityFract / .01, 0., 1.);
      float smoothAngle = clamp((.3 - angleNorm) / .05, 0., 1.);
      if (smoothDensity * smoothAngle < .001) continue;

      vec3 panel = getPanel(angleNorm * TWO_PI + PI, uv, uvPx, invLength, aa);
      if (panel[0] <= .001) continue;
      float panelMask = panel[0] * smoothDensity * smoothAngle;
      float panelMap = panel[1];

      int colorIdx = idx % colorsCount;
      int nextColorIdx = (idx + 1) % colorsCount;

      vec4 colorA = premultipliedColors[colorIdx];
      vec4 colorB = premultipliedColors[nextColorIdx];

      colorA = mix(colorA, colorB, max(0., smoothstep(.0, .45, panelMap) - panelGrad));
      vec4 blended = blendColor(colorA, panelMask, panelMap, panel[2]);
      color = blended.rgb + color * (1. - blended.a);
      opacity = blended.a + opacity * (1. - blended.a);
    }


    for (int i = 0; i <= 20; i++) {
      if (i >= panelsNumber) break;

      int idx = panelsNumber - 1 - i;

      float offset = float(idx) / fPanelsNumber;
      if (set == 0) {
        offset += .5;
      }

      float densityFract = densityNormalizer * fract(-t + offset);
      float angleNorm = -densityFract / u_density;
      if (densityFract >= .5 || angleNorm < -.3) continue;

      float smoothDensity = clamp((.5 - densityFract) / .1, 0., 1.) * clamp(densityFract / .01, 0., 1.);
      float smoothAngle = clamp((angleNorm + .3) / .05, 0., 1.);
      if (smoothDensity * smoothAngle < .001) continue;

      vec3 panel = getPanel(angleNorm * TWO_PI + PI, uv, uvPx, invLength, aa);
      float panelMask = panel[0] * smoothDensity * smoothAngle;
      if (panelMask <= .001) continue;
      float panelMap = panel[1];

      int colorIdx = (colorsCount - (idx % colorsCount)) % colorsCount;
      if (colorIdx < 0) colorIdx += colorsCount;
      int nextColorIdx = (colorIdx + 1) % colorsCount;

      vec4 colorA = premultipliedColors[colorIdx];
      vec4 colorB = premultipliedColors[nextColorIdx];

      colorA = mix(colorA, colorB, max(0., smoothstep(.0, .45, panelMap) - panelGrad));
      vec4 blended = blendColor(colorA, panelMask, panelMap, panel[2]);
      color = blended.rgb + color * (1. - blended.a);
      opacity = blended.a + opacity * (1. - blended.a);
    }
  }

  vec3 bgColor = u_colorBack.rgb * u_colorBack.a;
  color = color + bgColor * (1.0 - opacity);
  opacity = opacity + u_colorBack.a * (1.0 - opacity);

  ${Se}

  fragColor = vec4(color, opacity);
}
`;var Mo={maxColorCount:10},iu=`#version 300 es
precision mediump float;

uniform vec4 u_colors[${Mo.maxColorCount}];
uniform float u_colorsCount;

uniform float u_positions;
uniform float u_waveX;
uniform float u_waveXShift;
uniform float u_waveY;
uniform float u_waveYShift;
uniform float u_mixing;
uniform float u_grainMixer;
uniform float u_grainOverlay;

in vec2 v_objectUV;
out vec4 fragColor;

${R}
${oe}
${ke}

float valueNoise(vec2 st) {
  vec2 i = floor(st);
  vec2 f = fract(st);
  float a = hash21(i);
  float b = hash21(i + vec2(1.0, 0.0));
  float c = hash21(i + vec2(0.0, 1.0));
  float d = hash21(i + vec2(1.0, 1.0));
  vec2 u = f * f * (3.0 - 2.0 * f);
  float x1 = mix(a, b, u.x);
  float x2 = mix(c, d, u.x);
  return mix(x1, x2, u.y);
}

float noise(vec2 n, vec2 seedOffset) {
  return valueNoise(n + seedOffset);
}

vec2 getPosition(int i, float t) {
  float a = float(i) * .37;
  float b = .6 + mod(float(i), 3.) * .3;
  float c = .8 + mod(float(i + 1), 4.) * 0.25;

  float x = sin(t * b + a);
  float y = cos(t * c + a * 1.5);

  return .5 + .5 * vec2(x, y);
}

void main() {
  vec2 uv = v_objectUV;
  uv += .5;
  vec2 grainUV = uv * 1000.;

  float mixerGrain = 0.;
  if (u_grainMixer > 0.) {
    mixerGrain = .4 * u_grainMixer * (noise(grainUV, vec2(0.)) - .5);
  }

  float radius = smoothstep(0., 1., length(uv - .5));
  float center = 1. - radius;
  for (float i = 1.; i <= 2.; i++) {
    uv.x += u_waveX * center / i * cos(TWO_PI * u_waveXShift + i * 2. * smoothstep(.0, 1., uv.y));
    uv.y += u_waveY * center / i * cos(TWO_PI * u_waveYShift + i * 2. * smoothstep(.0, 1., uv.x));
  }

  vec3 color = vec3(0.);
  float opacity = 0.;
  float totalWeight = 0.;
  float positionSeed = 25. + .33 * u_positions;

  float m = clamp(u_mixing, 0., 1.);
  float mixingValue = m < .2 ? -2. * pow(1. - m / .2, 2.)
    : m < .75 ? pow((m - .2) / .55, .6)
    : 1. + 2. * pow((m - .75) / .25, 1.5);
  float mixing = pow(clamp(mixingValue, 0., 1.), .7);
  float power = mix(2., 1., mixing);
  float flatten = 1. / pow(max(mixingValue, 1.), 2.);
  float sharpen = exp2(3. * max(-mixingValue, 0.));

  float weights[${Mo.maxColorCount}];
  float maxWeight = 1e-20;
  for (int i = 0; i < ${Mo.maxColorCount}; i++) {
    if (i >= int(u_colorsCount)) break;

    vec2 pos = getPosition(i, positionSeed) + mixerGrain;
    float dist = pow(length(uv - pos), power);

    float w = 1. / (dist + 1e-3);
    float baseSharpness = mix(.0, 8., clamp(w, 0., 1.));
    float sharpness = mix(baseSharpness, 1., mixing);
    w = pow(w, sharpness * flatten);
    weights[i] = w;
    maxWeight = max(maxWeight, w);
  }

  for (int i = 0; i < ${Mo.maxColorCount}; i++) {
    if (i >= int(u_colorsCount)) break;

    float w = weights[i];
    if (sharpen > 1.) {
      w = pow(w / maxWeight, sharpen);
    }
    color += u_colors[i].rgb * u_colors[i].a * w;
    opacity += u_colors[i].a * w;
    totalWeight += w;
  }

  color /= max(1e-4, totalWeight);
  opacity /= max(1e-4, totalWeight);

  if (u_grainOverlay > 0.) {
    float grainOverlay = valueNoise(rotate(grainUV, 1.) + vec2(3.));
    grainOverlay = mix(grainOverlay, valueNoise(rotate(grainUV, 2.) + vec2(-1.)), .5);
    grainOverlay = pow(grainOverlay, 1.3);

    float grainOverlayV = grainOverlay * 2. - 1.;
    vec3 grainOverlayColor = vec3(step(0., grainOverlayV));
    float grainOverlayStrength = (u_grainOverlay <= 1. ? u_grainOverlay : sqrt(u_grainOverlay)) * abs(grainOverlayV);
    grainOverlayStrength = pow(grainOverlayStrength, .8);
    color = mix(color, grainOverlayColor, min(1., .35 * grainOverlayStrength));

    opacity += .5 * grainOverlayStrength;
  }
  opacity = clamp(opacity, 0., 1.);

  fragColor = vec4(color, opacity);
}
`;var zi={maxColorCount:10},ru=`#version 300 es
precision mediump float;

uniform vec4 u_colorBack;
uniform vec4 u_colors[${zi.maxColorCount}];
uniform float u_colorsCount;

uniform float u_radius;
uniform float u_focalDistance;
uniform float u_focalAngle;
uniform float u_falloff;
uniform float u_mixing;
uniform float u_distortion;
uniform float u_distortionShift;
uniform float u_distortionFreq;
uniform float u_grainMixer;
uniform float u_grainOverlay;

in vec2 v_objectUV;
out vec4 fragColor;

${R}
${oe}
${ke}

float valueNoise(vec2 st) {
  vec2 i = floor(st);
  vec2 f = fract(st);
  float a = hash21(i);
  float b = hash21(i + vec2(1.0, 0.0));
  float c = hash21(i + vec2(0.0, 1.0));
  float d = hash21(i + vec2(1.0, 1.0));
  vec2 u = f * f * (3.0 - 2.0 * f);
  float x1 = mix(a, b, u.x);
  float x2 = mix(c, d, u.x);
  return mix(x1, x2, u.y);
}

float noise(vec2 n, vec2 seedOffset) {
  return valueNoise(n + seedOffset);
}

vec2 getPosition(int i, float t) {
  float a = float(i) * .37;
  float b = .6 + mod(float(i), 3.) * .3;
  float c = .8 + mod(float(i + 1), 4.) * 0.25;

  float x = sin(t * b + a);
  float y = cos(t * c + a * 1.5);

  return .5 + .5 * vec2(x, y);
}

float blendCurve(float mLinear, float width, float aa, float quadBlend) {
  float t = clamp((mLinear - (0.5 - width - aa)) / (2. * width + 2. * aa), 0., 1.);
  float p = 2. - quadBlend;
  float m = t < 0.5
    ? 0.5 * pow(2. * t, p)
    : 1. - 0.5 * pow(2. * (1. - t), p);
  return mix(m, m * m, 0.5 * quadBlend);
}

void main() {
  vec2 uv = 2. * v_objectUV;
  vec2 grainUV = uv * 1000.;

  vec2 center = vec2(0.);
  float angleRad = -radians(u_focalAngle + 90.);
  vec2 focalPoint = vec2(cos(angleRad), sin(angleRad)) * u_focalDistance;
  float radius = u_radius;

  vec2 c_to_uv = uv - center;
  vec2 f_to_uv = uv - focalPoint;
  vec2 f_to_c = center - focalPoint;
  float r = length(c_to_uv);

  float fragAngle = atan(c_to_uv.y, c_to_uv.x);
  float angleDiff = fract((fragAngle - angleRad + PI) / TWO_PI) * TWO_PI - PI;

  float halfAngle = acos(clamp(radius / max(u_focalDistance, 1e-4), 0.0, 1.0));
  float e0 = 0.6 * PI, e1 = halfAngle;
  float lo = min(e0, e1), hi = max(e0, e1);
  float s  = smoothstep(lo, hi, abs(angleDiff));
  float isInSector = (e1 >= e0) ? (1.0 - s) : s;

  float a = dot(f_to_uv, f_to_uv);
  float b = -2.0 * dot(f_to_uv, f_to_c);
  float c = dot(f_to_c, f_to_c) - radius * radius;

  float discriminant = b * b - 4.0 * a * c;
  float t = 1.0;

  if (discriminant >= 0.0) {
    float sqrtD = sqrt(discriminant);
    float div = max(1e-4, 2.0 * a);
    float t0 = (-b - sqrtD) / div;
    float t1 = (-b + sqrtD) / div;
    t = max(t0, t1);
    if (t < 0.0) t = 0.0;
  }

  float dist = length(f_to_uv);
  float normalized = dist / max(1e-4, length(f_to_uv * t));
  float shape = clamp(normalized, 0.0, 1.0);

  float falloffMapped = mix(.2 + .8 * max(0., u_falloff + 1.), mix(1., 15., u_falloff * u_falloff), step(.0, u_falloff));

  float falloffExp = mix(falloffMapped, 1., shape);
  shape = pow(shape, falloffExp);
  shape = 1. - clamp(shape, 0., 1.);


  float outerMask = .002;
  float outer = 1.0 - smoothstep(radius - outerMask, radius + outerMask, r);
  outer = mix(outer, 1., isInSector);

  shape = mix(0., shape, outer);
  shape *= 1. - smoothstep(radius - .01, radius, r);

  float angle = atan(f_to_uv.y, f_to_uv.x);
  shape -= pow(u_distortion, 2.) * shape * pow(abs(sin(PI * clamp(length(f_to_uv) - 0.2 + u_distortionShift, 0.0, 1.0))), 4.0) * (sin(u_distortionFreq * angle) + cos(floor(0.65 * u_distortionFreq) * angle));

  float mixerGrain = 0.;
  if (u_grainMixer > 0.) {
    mixerGrain = .4 * u_grainMixer * (noise(grainUV, vec2(0.)) - .5);
  }

  float mixer = shape * u_colorsCount + mixerGrain;
  vec4 gradient = u_colors[0];
  gradient.rgb *= gradient.a;

  float outerShape = 0.;
  float quadBlend = clamp((u_mixing - 0.5) * 2., 0., 1.);
  float edgeWidth = clamp(u_mixing, 0., .5);
  float colorWidth = edgeWidth + max(u_mixing - 1., 0.);
  for (int i = 1; i < ${zi.maxColorCount+1}; i++) {
    if (i > int(u_colorsCount)) break;
    float mLinear = clamp(mixer - float(i - 1), 0.0, 1.0);

    float aa = fwidth(mLinear);
    float m = blendCurve(mLinear, colorWidth, aa, quadBlend);

    if (i == 1) {
      outerShape = blendCurve(mLinear, edgeWidth, aa, quadBlend);
    }

    vec4 c = u_colors[i - 1];
    c.rgb *= c.a;
    gradient = mix(gradient, c, m);
  }

  vec3 color = gradient.rgb * outerShape;
  float opacity = gradient.a * outerShape;

  vec3 bgColor = u_colorBack.rgb * u_colorBack.a;
  color = color + bgColor * (1.0 - opacity);
  opacity = opacity + u_colorBack.a * (1.0 - opacity);

  if (u_grainOverlay > 0.) {
    float grainOverlay = valueNoise(rotate(grainUV, 1.) + vec2(3.));
    grainOverlay = mix(grainOverlay, valueNoise(rotate(grainUV, 2.) + vec2(-1.)), .5);
    grainOverlay = pow(grainOverlay, 1.3);

    float grainOverlayV = grainOverlay * 2. - 1.;
    vec3 grainOverlayColor = vec3(step(0., grainOverlayV));
    float grainOverlayStrength = (u_grainOverlay <= 1. ? u_grainOverlay : sqrt(u_grainOverlay)) * abs(grainOverlayV);
    grainOverlayStrength = pow(grainOverlayStrength, .8);
    color = mix(color, grainOverlayColor, min(1., .35 * grainOverlayStrength));

    opacity += .5 * grainOverlayStrength;
  }
  opacity = clamp(opacity, 0., 1.);

  fragColor = vec4(color, opacity);
}
`;var gl={maxCrumpleCount:15},nu=`#version 300 es
precision mediump float;

uniform sampler2D u_image;
uniform bool u_isImage;
uniform float u_imageAspectRatio;

uniform vec4 u_colorBack;
uniform vec4 u_colorPaper;
uniform vec4 u_colorShadow;

uniform float u_blending;
uniform float u_distortion;
uniform bool u_clip;
uniform float u_angle;
uniform float u_seed;

uniform float u_roughness;
uniform float u_roughnessSize;
uniform float u_roughnessRows;
uniform float u_fiber;
uniform float u_fiberSize;
uniform float u_folds;
uniform float u_foldSizeX;
uniform float u_foldSizeY;
uniform float u_foldOffsetX;
uniform float u_foldOffsetY;
uniform float u_wrinkles;
uniform float u_wrinkleSize;
uniform float u_crumples;
uniform float u_crumpleCount;
uniform float u_drops;

uniform sampler2D u_noiseTexture;

in vec2 v_imageUV;
out vec4 fragColor;

float getUvFrame(vec2 uv) {
  vec2 invAA = .5 / clamp(fwidth(uv), 1e-5, .02);
  vec2 lo = clamp(uv * invAA + .5, 0., 1.);
  vec2 hi = clamp((1. - uv) * invAA + .5, 0., 1.);
  return lo.x * hi.x * lo.y * hi.y;
}

float lst(float edge0, float edge1, float x) {
  return clamp((x - edge0) / (edge1 - edge0), 0.0, 1.0);
}

${R}
${ke}
${qm}

float sizeScale(float size, float smallScale, float bigScale) {
  return size <= 1. ? mix(smallScale, bigScale, size) : bigScale / size;
}

float getRoughness(vec2 p, vec2 lightDir, vec2 seedShift, float basePixel) {
  vec2 u = p / vec2(2, 4);
  float w = 100. * basePixel;
  float eps = 4. * w;

  float size = sizeScale(u_roughnessSize, 3.2, .8);
  float logLac = log2(2.1);
  float level = -log2(w + 1e-8) / logLac;
  float baseLevel = floor(level) - 2.;
  float fade = fract(level);

  vec2 px = (u.x + vec2(eps, -eps)) * .1;
  float py = u.y * .1;

  vec2 sum = vec2(0.);
  float norm = 0., amp = .5;
  float freq = exp2(baseLevel * logLac);
  for (int i = 0; i < 4; i++) {
    float absIdx = baseLevel + float(i);
    vec2 qx = size * px * freq;
    float qy = size * py * freq;

    float wi = 1.;
    if (i == 0) wi = 1. - fade;
    if (i == 3) wi = fade;

    vec2 fx = fract(qx);
    float fy = fract(qy);
    vec2 shift = .5 + absIdx * .3 + seedShift;
    float uvY = floor(qy) / 50. + shift.y;
    vec2 s0a = textureLod(u_noiseTexture, fract(vec2(floor(qx.x) / 50. + shift.x, uvY)), 0.).rg;
    vec2 s1a = textureLod(u_noiseTexture, fract(vec2( ceil(qx.x) / 50. + shift.x, uvY)), 0.).rg;
    vec2 s0b = textureLod(u_noiseTexture, fract(vec2(floor(qx.y) / 50. + shift.x, uvY)), 0.).rg;
    vec2 s1b = textureLod(u_noiseTexture, fract(vec2( ceil(qx.y) / 50. + shift.x, uvY)), 0.).rg;
    vec2 ny0 = mix(vec2(s0a.r, s0b.r), vec2(s0a.g, s0b.g), fy);
    vec2 ny1 = mix(vec2(s1a.r, s1b.r), vec2(s1a.g, s1b.g), fy);
    vec2 n = mix(ny0, ny1, fx);

    sum += amp * wi * n;
    norm += amp * wi;
    amp *= .8;
    freq *= 2.1;
  }

  vec2 r = sum / norm;
  float dx = .5 + r.x - r.y;
  float grain = 3. * dx * dx - .7;

  float rowBand = fract(dot(p, lightDir) * .05 * size);
  return grain + .6 * u_roughnessRows * (rowBand - .5);
}

float getFiber(vec2 p, vec2 seedShift, float basePixel) {
  float size = sizeScale(u_fiberSize, 4., 1.);
  float w = 50. * basePixel;
  float level = -log2(w + 1e-8);
  float baseLevel = floor(level) - 3.;
  float fade = fract(level);

  vec2 grad = vec2(0.);
  float scale = 1.;
  float amp = 1.;
  float freq = pow(1.7, baseLevel);
  for (int i = 0; i < 5; i++) {
    float absIdx = baseLevel + float(i);
    vec2 q = size * p * freq;

    float an = absIdx * .8;
    float rc = cos(an), rs = sin(an);
    q = vec2(rc * q.x - rs * q.y, rs * q.x + rc * q.y);

    float wi = 1.;
    if (i == 0) wi = 1. - fade;
    if (i == 4) wi = fade;

    vec2 iq = floor(q);
    vec2 fq = fract(q);
    float shift = absIdx * .3;
    vec4 uv = fract(vec4(iq, iq + 1.) / 50. + .5 + shift + seedShift.xyxy);
    float aF = textureLod(u_noiseTexture, uv.xy, 0.).b;
    float bF = textureLod(u_noiseTexture, uv.zy, 0.).b;
    float cF = textureLod(u_noiseTexture, uv.xw, 0.).b;
    float dF = textureLod(u_noiseTexture, uv.zw, 0.).b;
    vec2 u = fq * fq * (3. - 2. * fq);
    vec2 du = 8. * fq * (1. - fq);
    float dx = du.x * mix(bF - aF, dF - cF, u.y);
    float dy = du.y * mix(cF - aF, dF - bF, u.x);
    grad += wi * amp * scale * vec2(rc * dx + rs * dy, -rs * dx + rc * dy);
    scale *= 1.7;
    amp *= .5;
    freq *= 1.7;
  }

  return clamp(.333 * length(grad), 0., 1.);
}

vec2 smoothNoise(vec2 p) {
  vec2 t = p * 50. - .5;
  vec2 i = floor(t);
  vec2 f = fract(t);
  f = f * f * (3. - 2. * f);
  return textureLod(u_noiseTexture, fract((i + f + .5) / vec2(50.)), 0.).rg;
}

float getDrops(vec2 uv, vec2 seedShift) {
  vec2 iDropsUV = floor(uv);
  vec2 fDropsUV = fract(uv);
  float dropsMinDist = 1.;
  for (int y = -1; y < 2; y += 1) {
    for (int x = -1; x < 2; x += 1) {
      vec2 neighbor = vec2(float(y), float(x));
      vec2 offset = hash22(iDropsUV + neighbor + 50. * seedShift);
      vec2 pos = neighbor + offset - fDropsUV;
      dropsMinDist *= min(1., dot(pos, pos));
    }
  }
  return .5 * lst(.09, .08, sqrt(sqrt(dropsMinDist)));
}

vec2 getCellTilt(float idx, float radius) {
  vec2 rand = hash22(vec2(idx + 31., idx * u_seed + 17.));
  float an = rand.x * TWO_PI;
  return vec2(cos(an), sin(an)) * mix(.3, 1.7, rand.y * rand.y) * mix(.7, 1., radius);
}

vec2 getCrumpleDetail(vec2 uv, float freq, float shift, float basePixel, out float depth) {
  depth = 0.;
  vec2 v = uv * freq;
  float pixel = .9 * freq * basePixel;
  vec2 base = floor(v);
  float n1 = 9., n2 = 9.;
  vec2 s1 = vec2(0.), s2 = vec2(0.), q1 = vec2(0.), q2 = vec2(0.);

  for (int y = -1; y <= 1; y++) {
    for (int x = -1; x <= 1; x++) {
      vec2 cell = base + vec2(float(x), float(y));
      vec2 q = hash22(vec2(cell.y * 1.9 + 3.1 + shift, cell.x * 1.3 + .11 * u_seed));
      float keep = .8;
      if (q.y > keep) continue;

      vec2 r = hash22(vec2(cell.x + .37 * u_seed + shift + 11.1, cell.y - .21 * u_seed + 5.7));
      vec2 s = cell + .06 + .88 * r;

      vec2 d = v - s;
      float dsq = dot(d, d);
      if (dsq < n1) {
        n2 = n1;
        s2 = s1;
        q2 = q1;
        n1 = dsq;
        s1 = s;
        q1 = q;
      } else if (dsq < n2) {
        n2 = dsq;
        s2 = s;
        q2 = q;
      }
    }
  }

  if (n1 > 8.) return vec2(0.);

  float an1 = q1.x * TWO_PI, mag1 = q1.y / .8;
  vec2 t1 = vec2(cos(an1), sin(an1)) * mix(.3, 1.7, mag1 * mag1);
  float an2 = q2.x * TWO_PI, mag2 = q2.y / .8;
  vec2 t2 = vec2(cos(an2), sin(an2)) * mix(.3, 1.7, mag2 * mag2);

  vec2 span = s1 - s2;
  float spanLen = max(length(span), 1e-4);
  float toEdge = (n2 - n1) / (2. * spanLen);

  float pair = hash21(s1 + s2 + 1.7 * abs(s1 - s2));
  float pairSoft = .05 + .1 * step(pair, .4);
  float b = clamp(toEdge / max(1.5 * pixel, .5 * pairSoft), 0., 1.);
  b = b * b * (3. - 2. * b);
  float d1 = max(sqrt(n1), 1e-4);
  depth = .2 * d1;
  float shoulderAmt = max(0., 1. - toEdge / .42) * b;
  vec2 shoulder = vec2(0.);
  if (shoulderAmt > 0.) {
    float d2 = max(sqrt(n2), 1e-4);
    shoulder = shoulderAmt * ((v - s2) / d2 - (v - s1) / d1);
  }

  vec2 mid = .5 * (t1 + t2);
  return mid + (t1 - mid) * b + .9 * shoulder;
}

vec4 getCrumples(vec2 uv) {
  float crumpleN = max(2., floor(u_crumpleCount + .5));
  float near = 60000., nearB = 60000.;
  float idx = 0., rad = 0.;
  vec2 nearP = vec2(0.), nearPb = vec2(0.);
  vec4 seeds[${gl.maxCrumpleCount}];
  for (int i = 0; i < ${gl.maxCrumpleCount}; i++) {
    if (float(i) >= crumpleN) break;
    vec2 rand = hash22(vec2(float(i), float(i) * u_seed));
    float an = rand.x * TWO_PI;
    vec2 p = vec2(cos(an), sin(an)) * rand.y;
    seeds[i] = vec4(p, rand);

    vec2 d = uv - p;
    float dsq = dot(d, d);
    if (dsq < near) {
      nearB = near;
      nearPb = nearP;
      near = dsq;
      idx = float(i);
      rad = rand.y;
      nearP = p;
    } else if (dsq < nearB) {
      nearB = dsq;
      nearPb = p;
    }
  }
  float l = sqrt(near), lb = sqrt(nearB);
  vec2 dir = (uv - nearP) / max(l, 1e-4);
  float edge = lst(0., .5, lb - l);

  float shoulderLimit = l + .5;

  vec2 tilt = getCellTilt(idx, rad);
  float tiltSum = 1.;
  vec2 wide = vec2(0.);
  float wideSum = 0.;
  float toEdge = 9., edgeSoft = 0.;

  for (int i = 0; i < ${gl.maxCrumpleCount}; i++) {
    if (float(i) >= crumpleN) break;
    if (float(i) == idx) continue;
    vec4 seed = seeds[i];
    vec2 p = seed.xy;
    vec2 rand = seed.zw;

    vec2 d = uv - p;
    float dsq = dot(d, d);

    if (dsq < shoulderLimit * shoulderLimit) {
      float di = sqrt(dsq);
      float shoulder = lst(.5, 0., di - l);
      wide += shoulder * (d / max(di, 1e-4) - dir);
      wideSum += shoulder;
    }

    float pairSoft = .01 + .05 * step(.2, rand.x) + .3 * rand.y;
    float toBisector = (dsq - near) / (.2 * max(length(p - nearP), 1e-4));
    if (toBisector < toEdge) {
      toEdge = toBisector;
      edgeSoft = pairSoft;
    }

    float w = 1. - toBisector / pairSoft;
    if (w > 0.) {
      w *= w;
      tilt += w * getCellTilt(float(i), rand.y);
      tiltSum += w;
    }
  }

  float blend = clamp(toEdge / edgeSoft, 0., 1.);
  vec2 sharp = (1. - edge) * ((uv - nearPb) / max(lb, 1e-4) - dir);
  vec2 rounding = mix(sharp, wide / max(wideSum, 1.), min(2. * edgeSoft, 1.));
  float radial = l / max(l + toEdge, 1e-4);

  return vec4(tilt / tiltSum + rounding * blend * radial, .2 * l, edge);
}

void getFolds(vec2 coord, vec2 offset, vec2 count, vec2 noise, vec2 baseFwidth, out vec2 slope, out vec2 dark, out vec2 lift) {
  vec2 g = coord * count + .5 * offset + noise;
  vec2 dx = fract(g) - .5;
  vec2 adx = abs(dx);
  float foldRadius = .3;
  vec2 t = clamp(adx / foldRadius, 0., 1.);
  dark = t * t * (3. - 2. * t);
  lift = 1. - t;
  lift *= lift;

  vec2 crease = clamp(dx / max(count * baseFwidth, 1e-5), -1., 1.);
  slope = crease * (1. - dark);

  vec2 lineWidth = .02 * count * mix(vec2(2.5), vec2(.8), dark.yx) + .1 * noise;
  slope -= 1. - smoothstep(vec2(0.), lineWidth, adx);
}

void main() {

  vec2 patternUV = (v_imageUV - .5) * vec2(u_imageAspectRatio, 1.);
  float basePixel = max(length(dFdx(patternUV)), length(dFdy(patternUV)));
  vec2 baseFwidth = fwidth(patternUV);

  float pattern = 0.;

  float crumpleDepth = 0.;
  float wrinkleDepth = 0.;
  float foldDepth = 0.;
  float roughness = 0.;
  float fiber = 0.;
  float drops = 0.;

  float grazing = 0.7;
  float lightRad = radians(u_angle);
  vec2 lightDir = vec2(sin(lightRad), -cos(lightRad));
  float foldAngleInSector = mod(u_angle, 90.);
  float foldLightRad = radians(u_angle - foldAngleInSector + mix(12., 78., foldAngleInSector / 90.));
  vec2 foldLightDir = vec2(sin(foldLightRad), -cos(foldLightRad));
  vec2 relief = vec2(0.);
  vec2 foldSlope = vec2(0.);
  float reliefAmount = 0.;
  float foldInk = 1.;
  vec2 crumpleFlow = vec2(0.);

  vec2 warpNoise = vec2(0.);
  if (u_crumples > 0. || u_folds > 0. || u_wrinkles > 0.) {
    warpNoise = smoothNoise(patternUV * .1 + .2 + .6 * fract(.017 * u_seed)) - .5;
  }
  vec2 crumplesUV = (patternUV * .9) + .012 * warpNoise;

  if (u_crumples > 0.) {
    vec4 crumples = getCrumples(crumplesUV);

    vec2 crumpleTilt = .5 * u_crumples * crumples.xy;
    crumpleTilt -= .1 * max(dot(crumpleTilt, lightDir), 0.) * lightDir;
    relief += crumpleTilt;
    reliefAmount += .6 * u_crumples;
    crumpleFlow = crumples.w * crumpleTilt;

    crumpleDepth = clamp(5. * crumples.z, 0., 1.);
  }

  if (u_wrinkles > 0.) {
    float detailFreq = sizeScale(u_wrinkleSize, 10., 1.);
    float detailAmp = .2;
    vec2 detailGrad = vec2(0.);
    float detailDepth = 0., depthSum = 0.;
    for (int i = 0; i < 3; i++) {
      float layerDepth;
      detailGrad += detailAmp * getCrumpleDetail(crumplesUV, detailFreq, 31. * float(i), basePixel, layerDepth);
      detailDepth += detailAmp * layerDepth;
      depthSum += detailAmp;
      detailAmp *= (.5 + .2 * detailGrad.x);
      detailFreq *= 2.1;
    }

    vec2 detailTilt = 1.5 * u_wrinkles * detailGrad;
    detailTilt -= .65 * max(dot(detailTilt, lightDir), 0.) * lightDir;
    relief += detailTilt;
    reliefAmount += .6 * u_wrinkles;

    wrinkleDepth = clamp(5. * detailDepth / max(depthSum, 1e-4), 0., 1.);
  }

  if (u_folds > 0.) {
    vec2 foldOffset = vec2(1. - 2. * u_foldOffsetX, 1. - 2. * u_foldOffsetY);
    vec2 foldCount = vec2(sizeScale(u_foldSizeX, 3., .5), sizeScale(u_foldSizeY, 3., .5));
    vec2 foldNoise = .005 * warpNoise * foldCount;
    vec2 uv = patternUV + .03 * crumpleFlow;

    vec2 slope, dark, lift;
    getFolds(uv, foldOffset, foldCount, foldNoise, baseFwidth, slope, dark, lift);

    foldSlope = u_folds * slope;
    reliefAmount += 1. * u_folds;
    vec2 ink = mix(vec2(.96), vec2(1.), dark);
    float flatness = dark.x * dark.y;
    foldInk *= mix(1., ink.x * ink.y * mix(.5, .3, flatness), u_folds);

    foldDepth = u_folds * (lift.y * foldLightDir.y - lift.x * foldLightDir.x);
  }

  float unlit = cos(grazing);
  float lit = unlit;

  if (reliefAmount > 0.) {
    float lightFalloff = clamp(.5 + dot(v_imageUV - .5, lightDir), 0., 1.);
    float lightPower = mix(.5, 1., lightFalloff);
    float slope = clamp(dot(relief, lightDir) + dot(foldSlope, foldLightDir), -1.2, 1.2);
    lit = max(cos(slope + grazing), 0.);

    pattern += (clamp(reliefAmount, 0., 1.) * unlit + (lit - unlit)) * foldInk * lightPower;
  }

  patternUV += .04 * crumpleFlow;

  vec2 seedShift = floor(fract(u_seed * vec2(.7548776662, .5698402909)) * 50.) / 50.;

  if (u_roughness > 0.) {
    roughness = u_roughness * getRoughness(1000. * patternUV, lightDir, seedShift, basePixel);
    pattern += roughness;
  }

  if (u_fiber > 0.) {
    fiber = u_fiber * getFiber(50. * patternUV, seedShift, basePixel);
    pattern += fiber;
  }

  if (u_drops > 0.) {
    drops = u_drops * getDrops(patternUV * 10., seedShift);
  }

  pattern = clamp(pattern, 0., 1.);

  vec3 backColor = u_colorBack.rgb * u_colorBack.a;
  float backOpacity = u_colorBack.a;
  vec3 baseColor = u_colorPaper.rgb * u_colorPaper.a;
  float baseOpacity = u_colorPaper.a;
  vec3 shadowColor = u_colorShadow.rgb * u_colorShadow.a;
  float shadowOpacity = u_colorShadow.a;

  float notClipped = u_clip ? .1 : 1.;
  vec2 imageCenteredUV = v_imageUV - .5;
  float edgeDist = 2. * max(abs(imageCenteredUV.x), abs(imageCenteredUV.y));
  float wrinkleDistortion = mix(.38, .0175, smoothstep(0., 1., edgeDist));
  float scaleDistortion = .15 * u_crumples * (crumpleDepth - .5) + wrinkleDistortion * u_wrinkles * (wrinkleDepth - .5) + .05 * foldDepth;
  vec2 linearDistortion = notClipped * .002 * lightDir * drops;
  float radialDistortion = notClipped * .02 * (roughness + fiber);
  vec2 centeredUV = imageCenteredUV * (1. - u_distortion * scaleDistortion);
  centeredUV -= u_distortion * linearDistortion;
  vec2 imageUV = .5 + centeredUV * (1. - abs(u_distortion) * radialDistortion * dot(centeredUV, centeredUV));

  vec3 color = shadowColor * pattern;
  float opacity = shadowOpacity * pattern;
  color += baseColor * (1. - opacity);
  opacity += baseOpacity * (1. - opacity);

  if (u_isImage) {
    float frame = getUvFrame(imageUV);
    vec4 image = texture(u_image, imageUV);
    image.rgb /= max(image.a, .0001);
    frame *= image.a;

    float maxC = max(max(image.r, image.g), image.b);
    float minC = min(min(image.r, image.g), image.b);
    float sat = maxC > 0. ? (maxC - minC) / maxC : 0.;
    float midC = image.r + image.g + image.b - maxC - minC;
    float secondaryness = maxC > minC ? (midC - minC) / (maxC - minC) : 0.;
    float satDampen = sat * (1. - .5 * secondaryness);
    float darkDampen = 1. - dot(vec3(.2126, .7152, .0722), image.rgb);
    float dampen = mix(0., .7, u_blending) * max(satDampen, darkDampen);

    vec3 paper = vec3(1.) - opacity + color;
    vec3 pic = image.rgb * paper * u_blending + image.rgb * (1. - u_blending);
    pic = mix(pic, vec3(1.), .6 * pow(dampen, 2. + 3. * pattern));

    color = mix(color, pic, frame);
    opacity = frame + opacity * (1. - frame);

    if (u_clip) {
      color *= frame;
      opacity *= frame;
    }
  }

  color *= mix(vec3(1.), .5 * u_colorShadow.rgb, drops * shadowOpacity);

  color += backColor * (1. - opacity);
  opacity += backOpacity * (1. - opacity);

  fragColor = vec4(color, opacity);
}
`;var su=`#version 300 es
precision mediump float;

uniform float u_time;

uniform vec4 u_colorBack;
uniform vec4 u_colorHighlight;

uniform sampler2D u_image;
uniform float u_imageAspectRatio;

uniform float u_size;
uniform float u_highlights;
uniform float u_layering;
uniform float u_edges;
uniform float u_caustic;
uniform float u_waves;

in vec2 v_imageUV;

out vec4 fragColor;

${R}
${oe}
${bt}

float getUvFrame(vec2 uv) {
  float aax = 2. * fwidth(uv.x);
  float aay = 2. * fwidth(uv.y);

  float left   = smoothstep(0., aax, uv.x);
  float right = 1.0 - smoothstep(1. - aax, 1., uv.x);
  float bottom = smoothstep(0., aay, uv.y);
  float top = 1.0 - smoothstep(1. - aay, 1., uv.y);

  return left * right * bottom * top;
}

mat2 rotate2D(float r) {
  return mat2(cos(r), sin(r), -sin(r), cos(r));
}

float getCausticNoise(vec2 uv, float t, float scale) {
  vec2 n = vec2(.1);
  vec2 N = vec2(.1);
  mat2 m = rotate2D(.5);
  for (int j = 0; j < 6; j++) {
    uv *= m;
    n *= m;
    vec2 q = uv * scale + float(j) + n + (.5 + .5 * float(j)) * (mod(float(j), 2.) - 1.) * t;
    n += sin(q);
    N += cos(q) / scale;
    scale *= 1.1;
  }
  return (N.x + N.y + 1.);
}

void main() {
  vec2 imageUV = v_imageUV;
  vec2 patternUV = v_imageUV - .5;
  patternUV = (patternUV * vec2(u_imageAspectRatio, 1.));
  patternUV /= (.01 + .09 * u_size);

  float t = u_time;

  float wavesNoise = snoise((.3 + .1 * sin(t)) * .1 * patternUV + vec2(0., .4 * t));

  float causticNoise = getCausticNoise(patternUV + u_waves * vec2(1., -1.) * wavesNoise, 2. * t, 1.5);

  if (u_layering > 0.) {
    causticNoise += u_layering * getCausticNoise(patternUV + 2. * u_waves * vec2(1., -1.) * wavesNoise, 1.5 * t, 2.);
  }
  causticNoise = causticNoise * causticNoise;

  float edgesDistortion = smoothstep(0., .1, imageUV.x);
  edgesDistortion *= smoothstep(0., .1, imageUV.y);
  edgesDistortion *= (smoothstep(1., 1.1, imageUV.x) + (1.0 - smoothstep(.8, .95, imageUV.x)));
  edgesDistortion *= (1.0 - smoothstep(.9, 1., imageUV.y));
  edgesDistortion = mix(edgesDistortion, 1., u_edges);

  float causticNoiseDistortion = .02 * causticNoise * edgesDistortion;

  float wavesDistortion = .1 * u_waves * wavesNoise;

  imageUV += vec2(wavesDistortion, -wavesDistortion);
  imageUV += (u_caustic * causticNoiseDistortion);

  float frame = getUvFrame(imageUV);

  vec4 image = texture(u_image, imageUV);
  vec4 backColor = u_colorBack;
  backColor.rgb *= backColor.a;

  vec3 color = backColor.rgb * (1. - image.a * frame) + image.rgb * frame;
  float opacity = backColor.a + image.a * frame;

  float hightlight = .025 * u_highlights * causticNoise;
  hightlight *= u_colorHighlight.a;
  color = mix(color, u_colorHighlight.rgb, .05 * u_highlights * causticNoise * u_colorHighlight.a);
  opacity += hightlight;

  color += hightlight * (.5 + .5 * wavesNoise);
  opacity += hightlight * (.5 + .5 * wavesNoise);

  opacity = clamp(opacity, 0., 1.);

  fragColor = vec4(color, opacity);
}
`;var uu=`#version 300 es
precision mediump float;

uniform vec2 u_resolution;
uniform float u_pixelRatio;

uniform vec4 u_colorBack;
uniform vec4 u_colorShadow;
uniform vec4 u_colorHighlight;

uniform sampler2D u_image;
uniform float u_imageAspectRatio;

uniform float u_size;
uniform float u_shadows;
uniform float u_angle;
uniform float u_stretch;
uniform float u_shape;
uniform float u_distortion;
uniform float u_highlights;
uniform float u_distortionShape;
uniform float u_shift;
uniform float u_blur;
uniform float u_edges;
uniform float u_marginLeft;
uniform float u_marginRight;
uniform float u_marginTop;
uniform float u_marginBottom;
uniform float u_grainMixer;
uniform float u_grainOverlay;

in vec2 v_imageUV;

out vec4 fragColor;

${R}
${oe}
${ke}

float valueNoise(vec2 st) {
  vec2 i = floor(st);
  vec2 f = fract(st);
  float a = hash21(i);
  float b = hash21(i + vec2(1.0, 0.0));
  float c = hash21(i + vec2(0.0, 1.0));
  float d = hash21(i + vec2(1.0, 1.0));
  vec2 u = f * f * (3.0 - 2.0 * f);
  float x1 = mix(a, b, u.x);
  float x2 = mix(c, d, u.x);
  return mix(x1, x2, u.y);
}

float getUvFrame(vec2 uv, float softness) {
  float aax = 2. * fwidth(uv.x);
  float aay = 2. * fwidth(uv.y);
  float left   = smoothstep(0., aax + softness, uv.x);
  float right  = 1. - smoothstep(1. - softness - aax, 1., uv.x);
  float bottom = smoothstep(0., aay + softness, uv.y);
  float top    = 1. - smoothstep(1. - softness - aay, 1., uv.y);
  return left * right * bottom * top;
}

const int MAX_RADIUS = 50;
vec4 getBlur(sampler2D tex, vec2 uv, vec2 texelSize, vec2 dir, float sigma) {
  if (sigma <= .5) return texture(tex, uv);
  int radius = int(min(float(MAX_RADIUS), ceil(3.0 * sigma)));

  float twoSigma2 = 2.0 * sigma * sigma;
  float gaussianNorm = 1.0 / sqrt(TWO_PI * sigma * sigma);

  vec4 sum = texture(tex, uv) * gaussianNorm;
  float weightSum = gaussianNorm;

  for (int i = 1; i <= MAX_RADIUS; i++) {
    if (i > radius) break;

    float x = float(i);
    float w = exp(-(x * x) / twoSigma2) * gaussianNorm;

    vec2 offset = dir * texelSize * x;
    vec4 s1 = texture(tex, uv + offset);
    vec4 s2 = texture(tex, uv - offset);

    sum += (s1 + s2) * w;
    weightSum += 2.0 * w;
  }

  return sum / weightSum;
}

vec2 rotateAspect(vec2 p, float a, float aspect) {
  p.x *= aspect;
  p = rotate(p, a);
  p.x /= aspect;
  return p;
}

float smoothFract(float x) {
  float f = fract(x);
  float w = fwidth(x);

  float edge = abs(f - 0.5) - 0.5;
  float band = smoothstep(-w, w, edge);

  return mix(f, 1.0 - f, band);
}

float marginMask(float t, float marginStart, float marginEnd, float edgeFrom, float edgeTo, float shift) {
  float fromStart = smoothstep(marginStart + edgeFrom, marginStart + edgeTo, t + shift);
  float fromEnd = smoothstep(marginEnd + edgeFrom, marginEnd + edgeTo, 1. - t + shift);
  return marginStart + marginEnd > 1. ? fromStart + fromEnd - fromStart * fromEnd : fromStart * fromEnd;
}

void main() {

  float patternRotation = -u_angle * PI / 180.;
  float patternSize = u_size <= 1. ? mix(200., 5., u_size) : 5. / u_size;
  float aaSize = min(u_size, 1.);

  vec2 uv = v_imageUV;

  vec2 uvMask = gl_FragCoord.xy / u_resolution.xy;
  float sw = .005;
  float mask =
  marginMask(uvMask.x, u_marginLeft, u_marginRight, 0., sw, sw) *
  marginMask(uvMask.y, u_marginBottom, u_marginTop, 0., sw, sw);
  float maskOuter =
  marginMask(uvMask.x, u_marginLeft, u_marginRight, -sw, 0., sw) *
  marginMask(uvMask.y, u_marginBottom, u_marginTop, -sw, 0., sw);
  float maskStroke = maskOuter - mask;
  float maskInner =
  marginMask(uvMask.x, u_marginLeft, u_marginRight, -2. * sw, 0., 0.) *
  marginMask(uvMask.y, u_marginBottom, u_marginTop, -2. * sw, 0., 0.);
  float maskStrokeInner = maskInner - mask;

  uv -= .5;
  uv *= patternSize;
  uv = rotateAspect(uv, patternRotation, u_imageAspectRatio);

  float curve = 0.;
  float patternY = uv.y / u_imageAspectRatio;
  if (u_shape > 4.5) {
    // pattern
    curve = .5 + .5 * sin(.5 * PI * uv.x) * cos(.5 * PI * patternY);
  } else if (u_shape > 3.5) {
    // zigzag
    curve = 10. * abs(fract(.1 * patternY) - .5);
  } else if (u_shape > 2.5) {
    // wave
    curve = 4. * sin(.23 * patternY);
  } else if (u_shape > 1.5) {
    // lines irregular
    curve = .5 + .5 * sin(.5 * uv.x) * sin(1.7 * uv.x);
  } else {
    // lines
  }

  vec2 UvToFract = uv + curve;
  vec2 fractOrigUV = fract(uv);
  vec2 floorOrigUV = floor(uv);

  float x = smoothFract(UvToFract.x);
  float xNonSmooth = fract(UvToFract.x) + .0001;

  float highlightsWidth = 2. * max(.001, fwidth(UvToFract.x));
  highlightsWidth += 2. * maskStrokeInner;
  float highlights = smoothstep(0., highlightsWidth, xNonSmooth);
  highlights *= smoothstep(1., 1. - highlightsWidth, xNonSmooth);
  highlights = 1. - highlights;
  highlights *= u_highlights;
  highlights = clamp(highlights, 0., 1.);
  highlights *= mask;

  float shadows = pow(x, 1.3);
  float distortion = 0.;
  float fadeX = 1.;
  float frameFade = 0.;

  float aa = fwidth(xNonSmooth);
  aa = max(aa, fwidth(uv.x));
  aa = max(aa, fwidth(UvToFract.x));
  aa = max(aa, .0001);

  if (u_distortionShape == 1.) {
    distortion = -pow(1.5 * x, 3.);
    distortion += (.5 - u_shift);

    frameFade = pow(1.5 * x, 3.);
    aa = max(.2, aa);
    aa += mix(.2, 0., aaSize);
    fadeX = smoothstep(0., aa, xNonSmooth) * smoothstep(1., 1. - aa, xNonSmooth);
    distortion = mix(.5, distortion, fadeX);
  } else if (u_distortionShape == 2.) {
    distortion = 2. * pow(x, 2.);
    distortion -= (.5 + u_shift);

    frameFade = pow(abs(x - .5), 4.);
    aa = max(.2, aa);
    aa += mix(.2, 0., aaSize);
    fadeX = smoothstep(0., aa, xNonSmooth) * smoothstep(1., 1. - aa, xNonSmooth);
    distortion = mix(.5, distortion, fadeX);
    frameFade = mix(1., frameFade, .5 * fadeX);
  } else if (u_distortionShape == 3.) {
    distortion = pow(2. * (xNonSmooth - .5), 6.);
    distortion -= .25;
    distortion -= u_shift;

    frameFade = 1. - 2. * pow(abs(x - .4), 2.);
    aa = .15;
    aa += mix(.1, 0., aaSize);
    fadeX = smoothstep(0., aa, xNonSmooth) * smoothstep(1., 1. - aa, xNonSmooth);
    frameFade = mix(1., frameFade, fadeX);

  } else if (u_distortionShape == 4.) {
    x = xNonSmooth;
    distortion = sin((x + .25) * TWO_PI);
    shadows = .5 + .5 * asin(distortion) / (.5 * PI);
    distortion *= .5;
    distortion -= u_shift;
    frameFade = .5 + .5 * sin(x * TWO_PI);
  } else if (u_distortionShape == 5.) {
    distortion -= pow(abs(x), .2) * x;
    distortion += .33;
    distortion -= 3. * u_shift;
    distortion *= .33;

    frameFade = .3 * (smoothstep(.0, 1., x));
    shadows = pow(x, 2.5);

    aa = max(.1, aa);
    aa += mix(.1, 0., aaSize);
    fadeX = smoothstep(0., aa, xNonSmooth) * smoothstep(1., 1. - aa, xNonSmooth);
    distortion *= fadeX;
  }

  vec2 dudx = dFdx(v_imageUV);
  vec2 dudy = dFdy(v_imageUV);
  vec2 grainUV = v_imageUV - .5;
  grainUV *= (.8 / vec2(length(dudx), length(dudy)));
  grainUV += .5;
  if (u_grainMixer > 0.) {
    float grain = valueNoise(grainUV);
    grain = smoothstep(.4, .7, grain);
    grain *= u_grainMixer;
    distortion = mix(distortion, 0., grain);
  }

  shadows = min(shadows, 1.);
  shadows += maskStrokeInner;
  shadows *= mask;
  shadows = min(shadows, 1.);
  shadows *= pow(u_shadows, 2.);
  shadows = clamp(shadows, 0., 1.);

  distortion *= 3. * u_distortion;
  frameFade *= u_distortion;

  fractOrigUV.x += distortion;
  floorOrigUV = rotateAspect(floorOrigUV, -patternRotation, u_imageAspectRatio);
  fractOrigUV = rotateAspect(fractOrigUV, -patternRotation, u_imageAspectRatio);

  uv = (floorOrigUV + fractOrigUV) / patternSize;
  uv += pow(maskStroke, 4.);

  uv += vec2(.5);

  uv = mix(v_imageUV, uv, smoothstep(0., .7, mask));
  float blur = mix(0., 50., u_blur);
  blur = mix(0., blur, smoothstep(.5, 1., mask));

  float edgeDistortion = mix(.0, .04, u_edges);
  edgeDistortion += .06 * frameFade * u_edges;
  edgeDistortion *= mask;
  float frame = getUvFrame(uv, edgeDistortion);

  float stretch = 1. - smoothstep(0., .5, xNonSmooth) * smoothstep(1., 1. - .5, xNonSmooth);
  stretch = pow(stretch, 2.);
  stretch *= mask;
  stretch *= getUvFrame(uv, .1 + .05 * mask * frameFade);
  uv.y = mix(uv.y, .5, u_stretch * stretch);

  vec4 image = getBlur(u_image, uv, 1. / u_resolution / u_pixelRatio, vec2(0., 1.), blur);
  vec4 backColor = u_colorBack;
  backColor.rgb *= backColor.a;
  vec4 highlightColor = u_colorHighlight;
  highlightColor.rgb *= highlightColor.a;
  vec4 shadowColor = u_colorShadow;

  vec3 color = highlightColor.rgb * highlights;
  float opacity = highlightColor.a * highlights;

  shadows = mix(shadows * shadowColor.a, 0., highlights);
  color = mix(color, shadowColor.rgb * shadowColor.a, .5 * shadows);
  color += .5 * pow(shadows, .5) * shadowColor.rgb;
  opacity += shadows;
  color = clamp(color, vec3(0.), vec3(1.));
  opacity = clamp(opacity, 0., 1.);

  color += image.rgb * (1. - opacity) * frame;
  opacity += image.a * (1. - opacity) * frame;

  color += backColor.rgb * (1. - opacity);
  opacity += backColor.a * (1. - opacity);

  if (u_grainOverlay > 0.) {
    float grainOverlay = valueNoise(rotate(grainUV, 1.) + vec2(3.));
    grainOverlay = mix(grainOverlay, valueNoise(rotate(grainUV, 2.) + vec2(-1.)), .5);
    grainOverlay = pow(grainOverlay, 1.3);

    float grainOverlayV = grainOverlay * 2. - 1.;
    vec3 grainOverlayColor = vec3(step(0., grainOverlayV));
    float grainOverlayStrength = (u_grainOverlay <= 1. ? u_grainOverlay : sqrt(u_grainOverlay)) * abs(grainOverlayV);
    grainOverlayStrength = pow(grainOverlayStrength, .8);
    grainOverlayStrength *= mask;
    color = mix(color, grainOverlayColor, min(1., .35 * grainOverlayStrength));

    opacity += .5 * grainOverlayStrength;
  }
  opacity = clamp(opacity, 0., 1.);

  fragColor = vec4(color, opacity);
}
`,fu={lines:1,linesIrregular:2,wave:3,zigzag:4,pattern:5},cu={prism:1,lens:2,contour:3,cascade:4,flat:5};var mu=`#version 300 es
precision mediump float;

uniform vec2 u_resolution;
uniform float u_pixelRatio;
uniform float u_originX;
uniform float u_originY;
uniform float u_fit;

uniform float u_scale;
uniform float u_rotation;
uniform float u_offsetX;
uniform float u_offsetY;

uniform vec4 u_colorFront;
uniform vec4 u_colorBack;
uniform vec4 u_colorHighlight;

uniform sampler2D u_image;
uniform float u_imageAspectRatio;

uniform float u_type;
uniform float u_pxSize;
uniform bool u_originalColors;
uniform bool u_inverted;
uniform float u_colorSteps;

out vec4 fragColor;

vec4 sampleImage(vec2 uv) {
  vec4 image = texture(u_image, uv);
  image.rgb /= max(image.a, .0001);
  return image;
}


${ke}
${R}

float getUvFrame(vec2 uv, vec2 pad) {
  float aa = 0.0001;

  float left   = smoothstep(-pad.x, -pad.x + aa, uv.x);
  float right  = smoothstep(1.0 + pad.x, 1.0 + pad.x - aa, uv.x);
  float bottom = smoothstep(-pad.y, -pad.y + aa, uv.y);
  float top    = smoothstep(1.0 + pad.y, 1.0 + pad.y - aa, uv.y);

  return left * right * bottom * top;
}

vec2 getImageUV(vec2 uv) {
  vec2 boxOrigin = vec2(.5 - u_originX, u_originY - .5);
  float r = u_rotation * PI / 180.;
  mat2 graphicRotation = mat2(cos(r), sin(r), -sin(r), cos(r));
  vec2 graphicOffset = vec2(-u_offsetX, u_offsetY);

  vec2 imageBoxSize;
  if (u_fit == 1.) { // contain
    imageBoxSize.x = min(u_resolution.x / u_imageAspectRatio, u_resolution.y) * u_imageAspectRatio;
  } else if (u_fit == 2.) { // cover
    imageBoxSize.x = max(u_resolution.x / u_imageAspectRatio, u_resolution.y) * u_imageAspectRatio;
  } else {
    imageBoxSize.x = min(10.0, 10.0 / u_imageAspectRatio * u_imageAspectRatio);
  }
  imageBoxSize.y = imageBoxSize.x / u_imageAspectRatio;
  vec2 imageBoxScale = u_resolution.xy / imageBoxSize;

  vec2 imageUV = uv;
  imageUV *= imageBoxScale;
  imageUV += boxOrigin * (imageBoxScale - 1.);
  imageUV += graphicOffset;
  imageUV /= u_scale;
  imageUV.x *= u_imageAspectRatio;
  imageUV = graphicRotation * imageUV;
  imageUV.x /= u_imageAspectRatio;

  imageUV += .5;
  imageUV.y = 1. - imageUV.y;

  return imageUV;
}

const int bayer2x2[4] = int[4](0, 2, 3, 1);
const int bayer4x4[16] = int[16](
0, 8, 2, 10,
12, 4, 14, 6,
3, 11, 1, 9,
15, 7, 13, 5
);

const int bayer8x8[64] = int[64](
0, 32, 8, 40, 2, 34, 10, 42,
48, 16, 56, 24, 50, 18, 58, 26,
12, 44, 4, 36, 14, 46, 6, 38,
60, 28, 52, 20, 62, 30, 54, 22,
3, 35, 11, 43, 1, 33, 9, 41,
51, 19, 59, 27, 49, 17, 57, 25,
15, 47, 7, 39, 13, 45, 5, 37,
63, 31, 55, 23, 61, 29, 53, 21
);

float getBayerValue(vec2 uv, int size) {
  ivec2 pos = ivec2(fract(uv / float(size)) * float(size));
  int index = pos.y * size + pos.x;

  if (size == 2) {
    return float(bayer2x2[index]) / 4.0;
  } else if (size == 4) {
    return float(bayer4x4[index]) / 16.0;
  } else if (size == 8) {
    return float(bayer8x8[index]) / 64.0;
  }
  return 0.0;
}


void main() {

  float pxSize = u_pxSize * u_pixelRatio;
  vec2 pxSizeUV = gl_FragCoord.xy - .5 * u_resolution;
  pxSizeUV /= pxSize;
  vec2 canvasPixelizedUV = (floor(pxSizeUV) + .5) * pxSize;
  vec2 normalizedUV = canvasPixelizedUV / u_resolution;

  vec2 imageUV = getImageUV(normalizedUV);
  vec2 ditheringNoiseUV = canvasPixelizedUV;
  vec4 image = sampleImage(imageUV);
  float frame = getUvFrame(imageUV, pxSize / u_resolution);

  int type = int(floor(u_type));
  float dithering = 0.0;

  float lum = dot(vec3(.2126, .7152, .0722), image.rgb);
  lum = u_inverted ? (1. - lum) : lum;

  switch (type) {
    case 1: {
      dithering = step(hash21(ditheringNoiseUV), lum);
    } break;
    case 2:
    dithering = getBayerValue(pxSizeUV, 2);
    break;
    case 3:
    dithering = getBayerValue(pxSizeUV, 4);
    break;
    default :
    dithering = getBayerValue(pxSizeUV, 8);
    break;
  }

  float colorSteps = max(floor(u_colorSteps), 1.);
  vec3 color = vec3(0.0);
  float opacity = 1.;

  dithering -= .5;
  float brightness = clamp(lum + dithering / colorSteps, 0.0, 1.0);
  brightness = mix(0.0, brightness, frame);
  brightness = mix(0.0, brightness, image.a);
  float quantLum = floor(brightness * colorSteps + 0.5) / colorSteps;
  quantLum = mix(0.0, quantLum, frame);

  if (u_originalColors == true) {
    vec3 normColor = image.rgb / max(lum, 0.001);
    color = normColor * quantLum;

    float quantAlpha = floor(image.a * colorSteps + 0.5) / colorSteps;
    opacity = mix(quantLum, 1., quantAlpha);
  } else {
    vec3 fgColor = u_colorFront.rgb * u_colorFront.a;
    float fgOpacity = u_colorFront.a;
    vec3 bgColor = u_colorBack.rgb * u_colorBack.a;
    float bgOpacity = u_colorBack.a;
    vec3 hlColor = u_colorHighlight.rgb * u_colorHighlight.a;
    float hlOpacity = u_colorHighlight.a;

    fgColor = mix(fgColor, hlColor, step(1.02 - .02 * u_colorSteps, brightness));
    fgOpacity = mix(fgOpacity, hlOpacity, step(1.02 - .02 * u_colorSteps, brightness));

    color = fgColor * quantLum;
    opacity = fgOpacity * quantLum;
    color += bgColor * (1.0 - opacity);
    opacity += bgOpacity * (1.0 - opacity);
  }

  fragColor = vec4(color, opacity);
}
`;var Dr={maxSamples:50},du=`#version 300 es
precision mediump float;

uniform sampler2D u_image;
uniform float u_imageAspectRatio;
uniform float u_spread;
uniform float u_bias;
uniform float u_angle;
uniform float u_perspective;
uniform float u_count;
uniform float u_dispersion;
uniform float u_dispersionShift;
uniform float u_dispersionColor;
uniform float u_focusCenter;
uniform float u_focusEdges;
uniform float u_swirl;
uniform float u_noise;
uniform float u_noiseFrequency;
uniform float u_noiseOffset;
uniform float u_lensBulge;
uniform float u_lensCircle;
uniform float u_grainMixer;
uniform float u_grainOverlay;
uniform float u_imageX;
uniform float u_imageY;

in vec2 v_imageUV;

out vec4 fragColor;

${R}
${ke}
${oe}

float valueNoise(vec2 st) {
  vec2 i = floor(st);
  vec2 f = fract(st);
  float a = hash21(i);
  float b = hash21(i + vec2(1., 0.));
  float c = hash21(i + vec2(0., 1.));
  float d = hash21(i + vec2(1., 1.));
  vec2 u = f * f * (3. - 2. * f);
  return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

float getUvFrame(vec2 uv) {
  vec2 invAA = 1. / clamp(fwidth(uv), 1e-5, .02);
  vec2 lo = clamp(uv * invAA + .5, 0., 1.);
  vec2 hi = clamp((1. - uv) * invAA + .5, 0., 1.);
  return lo.x * hi.x * lo.y * hi.y;
}

vec4 sampleOverWhite(vec2 uv) {
  vec4 img = texture(u_image, uv);
  float frame = getUvFrame(uv);
  float cover = img.a * frame;
  return vec4(1. - cover + img.rgb * frame, cover);
}

vec3 hueColor(float hue) {
  vec3 rgb = clamp(abs(mod(hue * 6. + vec3(0., 4., 2.), 6.) - 3.) - 1., 0., 1.);
  rgb = rgb * rgb * (3. - 2. * rgb);
  return rgb;
}

float boxInradius() {
  return .5 * min(u_imageAspectRatio, 1.);
}

float boxOutradius() {
  return .5 * length(vec2(u_imageAspectRatio, 1.));
}

float spreadReach() {
  float spread = abs(u_spread);
  return .7 * pow(spread, 1.3 + 2.7 * spread);
}

float innerCircleMask(float radius, float inradius) {
  return 1. - smoothstep(.5 * inradius, 1.1 * inradius, radius);
}

float dispersionCurve(float t, float biasPow) {
  float mirroredT = u_bias < 0. ? 1. - t : t;
  float curved = pow(mirroredT, biasPow);
  return u_bias < 0. ? 1. - curved : curved;
}

vec2 getSpread(vec2 fromCenter, float radius, vec2 warpedUV, float edgeAA, float inradius, float outradius, float reach, out float outStrength) {
  float angleRad = radians(u_angle);
  vec2 uniformDir = vec2(cos(angleRad), sin(angleRad));

  float invInradius = 1. / inradius;
  vec2 radialDir = fromCenter * invInradius;
  float maxLen = (outradius + reach) * invInradius;
  float radialLen = radius * invInradius;
  if (radialLen > maxLen) radialDir *= maxLen / radialLen;
  vec2 spreadDir = mix(uniformDir, radialDir, u_perspective);

  float bandProximity = smoothstep(inradius * .8, inradius, radius);
  float lensCircleMaxing = bandProximity * u_lensCircle * u_lensCircle * u_lensCircle;
  spreadDir = mix(spreadDir, radialDir, lensCircleMaxing);

  vec2 warpedAbs = abs(warpedUV - .5);
  float inner = mix(1., smoothstep(0., mix(inradius, outradius, u_focusCenter), radius), u_focusCenter);
  float boxDist = max(warpedAbs.x, warpedAbs.y) * 2.;
  float outer = mix(1., 1. - min(boxDist, 1.), u_focusEdges);
  float strength = inner * outer;

  strength *= mix(1., mix(.15, .03, max(-u_lensBulge, 0.)), lensCircleMaxing);

  vec2 outside = max(warpedAbs - .5, 0.);
  float margin = max(reach * length(spreadDir) * (1. - u_lensCircle), edgeAA);
  strength *= 1. - smoothstep(0., margin, length(outside));

  outStrength = strength;
  vec2 axis = spreadDir * (reach * strength);

  if (u_noise > 0.) {
    float turn = (valueNoise(fromCenter * u_noiseFrequency * 18. + u_noiseOffset * 30.) - .5) * 2. * u_noise;
    float cs = cos(turn), sn = sin(turn);
    axis = mat2(cs, -sn, sn, cs) * axis;
  }

  axis.x /= u_imageAspectRatio;
  return axis;
}

vec2 lensWarp(vec2 fromCenter, float radius, float inradius, out float bulgeFade) {
  bulgeFade = 1.;
  if (u_lensBulge == 0. && u_lensCircle <= 0.) return fromCenter;
  if (radius < 1e-5) return fromCenter;

  float r = radius;

  if (u_lensBulge != 0.) {
    float rn = radius / inradius;
    float bulge = abs(u_lensBulge) * (u_lensBulge > 0. ? 1.4 : 1.2);
    if (u_lensBulge > 0.) bulgeFade = 1. - smoothstep(1.45, 1.53, rn * bulge);
    float map = u_lensBulge > 0.
      ? tan(min(rn * bulge, 1.53)) / tan(bulge)
      : atan(rn * tan(bulge)) / bulge;
    float bulgeScale = map / rn;
    fromCenter *= bulgeScale;
    r *= bulgeScale;
  }

  if (u_lensCircle > 0.) {
    vec2 dir = fromCenter / max(r, 1e-5);
    vec2 halfBox = vec2(u_imageAspectRatio, 1.) * .5;
    float rBox = min(halfBox.x / max(abs(dir.x), 1e-4), halfBox.y / max(abs(dir.y), 1e-4));
    float band = inradius * mix(.03, .2, .5 * (u_lensBulge + 1.));
    float innerEdge = inradius - band;
    float over = smoothstep(0., 1., (r - innerEdge) / band);
    float g = r + (rBox - inradius) * pow(over, 14.);
    fromCenter = dir * mix(r, g, u_lensCircle);
  }

  return fromCenter;
}

void main() {
  vec2 uv = v_imageUV;

  float invAspect = 1. / u_imageAspectRatio;
  float inradius = boxInradius();
  float outradius = boxOutradius();
  float reach = spreadReach();

  vec2 fromCenter = uv - .5;
  fromCenter.x *= u_imageAspectRatio;
  float radius = length(fromCenter);

  float bulgeFade;
  vec2 warpedFromCenter = lensWarp(fromCenter, radius, inradius, bulgeFade);
  vec2 baseUV = vec2(warpedFromCenter.x * invAspect, warpedFromCenter.y) + .5;

  vec2 baseDerivative = fwidth(baseUV);
  float edgeAA = clamp(2. * max(baseDerivative.x, baseDerivative.y), .001, .02);

  float spreadStrength;
  vec2 spreadAxis = getSpread(fromCenter, radius, baseUV, edgeAA, inradius, outradius, reach, spreadStrength);
  if (u_spread < 0.) spreadAxis = -spreadAxis;

  vec2 grainUV = vec2(0.);
  if (u_grainMixer > 0. || u_grainOverlay > 0.) {
    vec2 dudx = dFdx(v_imageUV);
    vec2 dudy = dFdy(v_imageUV);
    grainUV = (v_imageUV - .5) * (.8 / vec2(length(dudx), length(dudy))) + .5;
  }

  if (u_grainMixer > 0.) {
    float grainSeed = valueNoise(grainUV);
    vec2 jit = fract(grainSeed * vec2(157.31, 113.57)) * 2. - 1.;
    spreadAxis += jit * .3 * u_grainMixer * length(spreadAxis);
  }

  float count = floor(u_count);
  int countInteger = int(count);

  float invCount = 1. / count;
  float invSpan = 1. / max(count - 1., 1.);
  float hueBase = u_dispersionColor + .5;
  float biasPower = 1. + 2. * abs(u_bias);
  vec2 tapBias = .5 - vec2(u_imageX, u_imageY);

  float centerAmount = clamp(1. - u_dispersionShift, 0., 1.);
  float edgesAmount = clamp(1. + u_dispersionShift, 0., 1.);
  float shiftCircle = exp2(u_dispersionShift - clamp(u_dispersionShift, -1., 1.));
  float dispersion = u_dispersion * mix(edgesAmount, centerAmount, innerCircleMask(radius, inradius * shiftCircle));
  float dispersionPower = pow(dispersion, .8);

  float warpedRadius = length(warpedFromCenter);
  float swirlAngle = u_swirl * .4 * PI * spreadStrength * u_spread * min(1., inradius / max(warpedRadius, 1e-4));

  vec3 colorSum = vec3(0.);
  vec3 weightSum = vec3(0.);
  float coverSum = 0.;

  for (int i = 0; i < ${Dr.maxSamples}; i++) {
    if (i >= countInteger) break;

    float layer = float(i);
    float hue = hueBase + layer * invCount;

    float spread = layer * invSpan;
    if (u_bias != 0.) spread = dispersionCurve(spread, biasPower);

    // mix(axis, -axis, spread) is axis scaled by the signed position along the fan
    float fanPos = 1. - 2. * spread;
    vec2 tapUV = baseUV + spreadAxis * fanPos - .5;

    if (u_swirl != 0.) {
      tapUV.x *= u_imageAspectRatio;
      tapUV = rotate(tapUV, swirlAngle * fanPos);
      tapUV.x *= invAspect;
    }

    vec4 tap = sampleOverWhite(tapUV + tapBias);
    vec3 weight = 1. - dispersionPower * hueColor(hue);

    colorSum += tap.rgb * weight;
    weightSum += weight;
    coverSum += tap.a;
  }

  vec3 color = colorSum / max(weightSum, 1e-4);
  float coverAvg = coverSum * invCount;

  float ground = min(color.r, min(color.g, color.b));
  float alpha = max(coverAvg, 1. - ground);
  vec3 premult = max(color - (1. - alpha), 0.);
  fragColor = vec4(premult, alpha) * bulgeFade;

  if (u_grainOverlay > 0.) {
    float grain = valueNoise(rotate(grainUV, 1.) + vec2(3.));
    grain = mix(grain, valueNoise(rotate(grainUV, 2.) + vec2(-1.)), .5);
    grain = pow(grain, 1.3);
    float grainV = grain * 2. - 1.;
    float grainStrength = pow((u_grainOverlay <= 1. ? u_grainOverlay : sqrt(u_grainOverlay)) * abs(grainV), .8) * fragColor.a;
    fragColor.rgb = mix(fragColor.rgb, vec3(step(0., grainV)) * fragColor.a, min(1., .35 * grainStrength));
  }
}
`;var Oi={maxColorCount:10},gu=`#version 300 es
precision highp float;

in mediump vec2 v_imageUV;
in mediump vec2 v_objectUV;
out vec4 fragColor;

uniform sampler2D u_image;
uniform float u_time;

uniform vec4 u_colorBack;
uniform vec4 u_colors[${Oi.maxColorCount}];
uniform float u_colorsCount;

uniform float u_angle;
uniform float u_noise;
uniform float u_innerGlow;
uniform float u_outerGlow;
uniform float u_contour;

#define TWO_PI 6.28318530718
#define PI 3.14159265358979323846

float getImgFrame(vec2 uv, float th) {
  float frame = 1.;
  frame *= smoothstep(0., th, uv.y);
  frame *= 1. - smoothstep(1. - th, 1., uv.y);
  frame *= smoothstep(0., th, uv.x);
  frame *= 1. - smoothstep(1. - th, 1., uv.x);
  return frame;
}

float circle(vec2 uv, vec2 c, vec2 r) {
  return 1. - smoothstep(r[0], r[1], length(uv - c));
}

float lst(float edge0, float edge1, float x) {
  return clamp((x - edge0) / (edge1 - edge0), 0.0, 1.0);
}

float sst(float edge0, float edge1, float x) {
  return smoothstep(edge0, edge1, x);
}

float shadowShape(vec2 uv, float t, float contour) {
  vec2 scaledUV = uv;

  // base shape tranjectory
  float posY = mix(-1., 2., t);

  // scaleX when it's moving down
  scaledUV.y -= .5;
  float mainCircleScale = sst(0., .8, posY) * lst(1.4, .9, posY);
  scaledUV *= vec2(1., 1. + 1.5 * mainCircleScale);
  scaledUV.y += .5;

  // base shape
  float innerR = .4;
  float outerR = 1. - .3 * (sst(.1, .2, t) * (1. - sst(.2, .5, t)));
  float s = circle(scaledUV, vec2(.5, posY - .2), vec2(innerR, outerR));
  float shapeSizing = sst(.2, .3, t) * sst(.6, .3, t);
  s = pow(s, 1.4);
  s *= 1.2;

  // flat gradient to take over the shadow shape
  float topFlattener = 0.;
  {
    float pos = posY - uv.y;
    float edge = 1.2;
    topFlattener = lst(-.4, 0., pos) * (1. - sst(.0, edge, pos));
    topFlattener = pow(topFlattener, 3.);
    float topFlattenerMixer = (1. - sst(.0, .3, pos));
    s = mix(topFlattener, s, topFlattenerMixer);
  }

  // apple right circle
  {
    float visibility = sst(.6, .7, t) * (1. - sst(.8, .9, t));
    float angle = -2. -t * TWO_PI;
    float rightCircle = circle(uv, vec2(.95 - .2 * cos(angle), .4 - .1 * sin(angle)), vec2(.15, .3));
    rightCircle *= visibility;
    s = mix(s, 0., rightCircle);
  }

  // apple top circle
  {
    float topCircle = circle(uv, vec2(.5, .19), vec2(.05, .25));
    topCircle += 2. * contour * circle(uv, vec2(.5, .19), vec2(.2, .5));
    float visibility = .55 * sst(.2, .3, t) * (1. - sst(.3, .45, t));
    topCircle *= visibility;
    s = mix(s, 0., topCircle);
  }

  float leafMask = circle(uv, vec2(.53, .13), vec2(.08, .19));
  leafMask = mix(leafMask, 0., 1. - sst(.4, .54, uv.x));
  leafMask = mix(0., leafMask, sst(.0, .2, uv.y));
  leafMask *= (sst(.5, 1.1, posY) * sst(1.5, 1.3, posY));
  s += leafMask;

  // apple bottom circle
  {
    float visibility = sst(.0, .4, t) * (1. - sst(.6, .8, t));
    s = mix(s, 0., visibility * circle(uv, vec2(.52, .92), vec2(.09, .25)));
  }

  // random balls that are invisible if apple logo is selected
  {
    float pos = sst(.0, .6, t) * (1. - sst(.6, 1., t));
    s = mix(s, .5, circle(uv, vec2(.0, 1.2 - .5 * pos), vec2(.1, .3)));
    s = mix(s, .0, circle(uv, vec2(1., .5 + .5 * pos), vec2(.1, .3)));

    s = mix(s, 1., circle(uv, vec2(.95, .2 + .2 * sst(.3, .4, t) * sst(.7, .5, t)), vec2(.07, .22)));
    s = mix(s, 1., circle(uv, vec2(.95, .2 + .2 * sst(.3, .4, t) * (1. - sst(.5, .7, t))), vec2(.07, .22)));
    s /= max(1e-4, sst(1., .85, uv.y));
  }

  s = clamp(0., 1., s);
  return s;
}

float blurEdge3x3(sampler2D tex, vec2 uv, vec2 dudx, vec2 dudy, float radius, float centerSample) {
  vec2 texel = 1.0 / vec2(textureSize(tex, 0));
  vec2 r = radius * texel;

  float w1 = 1.0, w2 = 2.0, w4 = 4.0;
  float norm = 16.0;
  float sum = w4 * centerSample;

  sum += w2 * textureGrad(tex, uv + vec2(0.0, -r.y), dudx, dudy).g;
  sum += w2 * textureGrad(tex, uv + vec2(0.0, r.y), dudx, dudy).g;
  sum += w2 * textureGrad(tex, uv + vec2(-r.x, 0.0), dudx, dudy).g;
  sum += w2 * textureGrad(tex, uv + vec2(r.x, 0.0), dudx, dudy).g;

  sum += w1 * textureGrad(tex, uv + vec2(-r.x, -r.y), dudx, dudy).g;
  sum += w1 * textureGrad(tex, uv + vec2(r.x, -r.y), dudx, dudy).g;
  sum += w1 * textureGrad(tex, uv + vec2(-r.x, r.y), dudx, dudy).g;
  sum += w1 * textureGrad(tex, uv + vec2(r.x, r.y), dudx, dudy).g;

  return sum / norm;
}

void main() {
  vec2 uv = v_objectUV + .5;
  uv.y = 1. - uv.y;

  vec2 imgUV = v_imageUV;
  imgUV -= .5;
  imgUV *= 0.5714285714285714;
  imgUV += .5;
  float imgSoftFrame = getImgFrame(imgUV, .03);

  vec4 img = texture(u_image, imgUV);
  vec2 dudx = dFdx(imgUV);
  vec2 dudy = dFdy(imgUV);

  if (img.a == 0.) {
    fragColor = u_colorBack;
    return;
  }

  float t = .1 * u_time;
  t -= .3;

  float tCopy = t + 1. / 3.;
  float tCopy2 = t + 2. / 3.;

  t = mod(t, 1.);
  tCopy = mod(tCopy, 1.);
  tCopy2 = mod(tCopy2, 1.);

  vec2 animationUV = imgUV - vec2(.5);
  float angle = -u_angle * PI / 180.;
  float cosA = cos(angle);
  float sinA = sin(angle);
  animationUV = vec2(
  animationUV.x * cosA - animationUV.y * sinA,
  animationUV.x * sinA + animationUV.y * cosA
  ) + vec2(.5);

  float shape = img[0];

  img[1] = blurEdge3x3(u_image, imgUV, dudx, dudy, 8., img[1]);

  float outerBlur = 1. - mix(1., img[1], shape);
  float innerBlur = mix(img[1], 0., shape);
  float contour = mix(img[2], 0., shape);

  outerBlur *= imgSoftFrame;

  float shadow = shadowShape(animationUV, t, innerBlur);
  float shadowCopy = shadowShape(animationUV, tCopy, innerBlur);
  float shadowCopy2 = shadowShape(animationUV, tCopy2, innerBlur);

  float inner = .8 + .8 * innerBlur;
  inner = mix(inner, 0., shadow);
  inner = mix(inner, 0., shadowCopy);
  inner = mix(inner, 0., shadowCopy2);

  inner *= mix(0., 2., u_innerGlow);

  inner += (u_contour * 2.) * contour;
  inner = min(1., inner);
  inner *= (1. - shape);

  float outer = 0.;
  {
    t *= 3.;
    t = mod(t - .1, 1.);

    outer = .9 * pow(outerBlur, .8);
    float y = mod(animationUV.y - t, 1.);
    float animatedMask = sst(.3, .65, y) * (1. - sst(.65, 1., y));
    animatedMask = .5 + animatedMask;
    outer *= animatedMask;
    outer *= mix(0., 5., pow(u_outerGlow, 2.));
    outer *= imgSoftFrame;
  }

  inner = pow(inner, 1.2);
  float heat = clamp(inner + outer, 0., 1.);

  heat += (.005 + .35 * u_noise) * (fract(sin(dot(uv, vec2(12.9898, 78.233))) * 43758.5453123) - .5);

  float mixer = heat * u_colorsCount;
  vec4 gradient = u_colors[0];
  gradient.rgb *= gradient.a;
  float outerShape = 0.;
  for (int i = 1; i < ${Oi.maxColorCount+1}; i++) {
    if (i > int(u_colorsCount)) break;
    float m = clamp(mixer - float(i - 1), 0., 1.);
    if (i == 1) {
      outerShape = m;
    }
    vec4 c = u_colors[i - 1];
    c.rgb *= c.a;
    gradient = mix(gradient, c, m);
  }

  vec3 color = gradient.rgb * outerShape;
  float opacity = gradient.a * outerShape;

  vec3 bgColor = u_colorBack.rgb * u_colorBack.a;
  color = color + bgColor * (1.0 - opacity);
  opacity = opacity + u_colorBack.a * (1.0 - opacity);

  color += .02 * (fract(sin(dot(uv + 1., vec2(12.9898, 78.233))) * 43758.5453123) - .5);

  fragColor = vec4(color, opacity);
}
`;function Rr(e){let t=document.createElement("canvas"),a=1e3;return new Promise((o,l)=>{let i=new Image;i.crossOrigin="anonymous",i.addEventListener("load",()=>{(typeof e=="string"?e.endsWith(".svg"):e.type==="image/svg+xml")&&(i.width=a,i.height=a);let r=i.naturalWidth/i.naturalHeight,n=Math.floor(a*.15),s=Math.ceil(n*2.5),u=a,d=a;r>1?d=Math.floor(a/r):u=Math.floor(a*r),t.width=u+2*s,t.height=d+2*s;let p=t.getContext("2d",{willReadFrequently:!0});if(!p)throw new Error("Failed to get canvas 2d context");p.fillStyle="white",p.fillRect(0,0,t.width,t.height),p.drawImage(i,s,s,u,d);let{width:c,height:h}=t,x=p.getImageData(0,0,c,h).data,v=c*h,f=new Uint8ClampedArray(v);for(let O=0;O<v;O++){let Y=O*4,k=x[Y]??0,xe=x[Y+1]??0,me=x[Y+2]??0;f[O]=.299*k+.587*xe+.114*me|0}let m=n,g=Math.max(1,Math.round(.12*n)),_=5,S=pu(f,c,h,m,3),C=pu(f,c,h,g,3),b=pu(f,c,h,_,1),z=p.createImageData(c,h),M=z.data;for(let O=0;O<v;O++){let Y=O*4;M[Y]=b[O]??0,M[Y+1]=S[O]??0,M[Y+2]=C[O]??0,M[Y+3]=255}p.putImageData(z,0,0),t.toBlob(O=>{if(!O){l(new Error("Failed to create PNG blob"));return}o({blob:O})},"image/png")}),i.addEventListener("error",()=>{l(new Error("Failed to load image"))}),i.src=typeof e=="string"?e:URL.createObjectURL(e)})}function Xm(e,t,a,o){if(o<=0)return e.slice();let l=new Uint8ClampedArray(t*a),i=new Uint32Array(t*a);for(let r=0;r<a;r++){let n=0;for(let s=0;s<t;s++){let u=r*t+s,d=e[u]??0;n+=d,i[u]=n+(r>0?i[u-t]??0:0)}}for(let r=0;r<a;r++){let n=Math.max(0,r-o),s=Math.min(a-1,r+o);for(let u=0;u<t;u++){let d=Math.max(0,u-o),p=Math.min(t-1,u+o),c=s*t+p,h=s*t+(d-1),y=(n-1)*t+p,x=(n-1)*t+(d-1),v=i[c]??0,f=d>0?i[h]??0:0,m=n>0?i[y]??0:0,g=d>0&&n>0?i[x]??0:0,_=v-f-m+g,S=(p-d+1)*(s-n+1);l[r*t+u]=Math.round(_/S)}}return l}function pu(e,t,a,o,l){if(o<=0||l<=1)return Xm(e,t,a,o);let i=e,r=e;for(let n=0;n<l;n++)r=Xm(i,t,a,o),i=r;return r}var hu=`#version 300 es
precision mediump float;

uniform sampler2D u_image;

uniform vec2 u_resolution;
uniform float u_time;

uniform vec4 u_colorBack;
uniform vec4 u_colorTint;

uniform float u_softness;
uniform float u_repetition;
uniform float u_shiftRed;
uniform float u_shiftBlue;
uniform float u_distortion;
uniform float u_contour;
uniform float u_angle;

uniform float u_shape;
uniform bool u_isImage;

in vec2 v_objectUV;
in vec2 v_responsiveUV;
in vec2 v_responsiveBoxGivenSize;
in vec2 v_imageUV;

out vec4 fragColor;

${R}
${oe}
${bt}

float getColorChanges(float c1, float c2, float stripe_p, vec3 w, float blur, float bump, float tint) {

  float ch = mix(c2, c1, smoothstep(.0, 2. * blur, stripe_p));

  float border = w[0];
  ch = mix(ch, c2, smoothstep(border, border + 2. * blur, stripe_p));

  if (u_isImage == true) {
    bump = smoothstep(.2, .8, bump);
  }
  border = w[0] + .4 * (1. - bump) * w[1];
  ch = mix(ch, c1, smoothstep(border, border + 2. * blur, stripe_p));

  border = w[0] + .5 * (1. - bump) * w[1];
  ch = mix(ch, c2, smoothstep(border, border + 2. * blur, stripe_p));

  border = w[0] + w[1];
  ch = mix(ch, c1, smoothstep(border, border + 2. * blur, stripe_p));

  float gradient_t = (stripe_p - w[0] - w[1]) / w[2];
  float gradient = mix(c1, c2, smoothstep(0., 1., gradient_t));
  ch = mix(ch, gradient, smoothstep(border, border + .5 * blur, stripe_p));

  // Tint color is applied with color burn blending
  ch = mix(ch, 1. - min(1., (1. - ch) / max(tint, 0.0001)), u_colorTint.a);
  return ch;
}

float getImgFrame(vec2 uv, float th) {
  float frame = 1.;
  frame *= smoothstep(0., th, uv.y);
  frame *= 1.0 - smoothstep(1. - th, 1., uv.y);
  frame *= smoothstep(0., th, uv.x);
  frame *= 1.0 - smoothstep(1. - th, 1., uv.x);
  return frame;
}

float blurEdge3x3(sampler2D tex, vec2 uv, vec2 dudx, vec2 dudy, float radius, float centerSample) {
  vec2 texel = 1.0 / vec2(textureSize(tex, 0));
  vec2 r = radius * texel;

  float w1 = 1.0, w2 = 2.0, w4 = 4.0;
  float norm = 16.0;
  float sum = w4 * centerSample;

  sum += w2 * textureGrad(tex, uv + vec2(0.0, -r.y), dudx, dudy).r;
  sum += w2 * textureGrad(tex, uv + vec2(0.0, r.y), dudx, dudy).r;
  sum += w2 * textureGrad(tex, uv + vec2(-r.x, 0.0), dudx, dudy).r;
  sum += w2 * textureGrad(tex, uv + vec2(r.x, 0.0), dudx, dudy).r;

  sum += w1 * textureGrad(tex, uv + vec2(-r.x, -r.y), dudx, dudy).r;
  sum += w1 * textureGrad(tex, uv + vec2(r.x, -r.y), dudx, dudy).r;
  sum += w1 * textureGrad(tex, uv + vec2(-r.x, r.y), dudx, dudy).r;
  sum += w1 * textureGrad(tex, uv + vec2(r.x, r.y), dudx, dudy).r;

  return sum / norm;
}

float lst(float edge0, float edge1, float x) {
  return clamp((x - edge0) / (edge1 - edge0), 0.0, 1.0);
}

void main() {

  const float firstFrameOffset = 2.8;
  float t = .3 * (u_time + firstFrameOffset);

  vec2 uv = v_imageUV;
  vec2 dudx = dFdx(v_imageUV);
  vec2 dudy = dFdy(v_imageUV);
  vec4 img = textureGrad(u_image, uv, dudx, dudy);

  if (u_isImage == false) {
    uv = v_objectUV + .5;
    uv.y = 1. - uv.y;
  }

  float cycleWidth = u_repetition;
  float edge = 0.;
  float contOffset = 1.;

  vec2 rotatedUV = uv - vec2(.5);
  float angle = (-u_angle + 70.) * PI / 180.;
  float cosA = cos(angle);
  float sinA = sin(angle);
  rotatedUV = vec2(
  rotatedUV.x * cosA - rotatedUV.y * sinA,
  rotatedUV.x * sinA + rotatedUV.y * cosA
  ) + vec2(.5);

  // u_contour is applied in 2 separate ranges:
  // - 0 to .4 sets the edge hardness, saturated above .4 (both branches below)
  // - .5 to 1 warps the stripes direction along the edges, inactive below .5 (see u_contour range 2)
  if (u_isImage == true) {
    float edgeRaw = img.r;
    edge = blurEdge3x3(u_image, uv, dudx, dudy, 6., edgeRaw);
    edge = pow(edge, 1.6);
    edge *= mix(0.0, 1.0, smoothstep(0.0, 0.4, u_contour));
  } else {
    if (u_shape < 1.) {
      // full-fill on canvas
      vec2 borderUV = v_responsiveUV + .5;
      float ratio = v_responsiveBoxGivenSize.x / v_responsiveBoxGivenSize.y;
      vec2 mask = min(borderUV, 1. - borderUV);
      vec2 pixel_thickness = min(250. / v_responsiveBoxGivenSize, vec2(.5));
      float maskX = smoothstep(0.0, pixel_thickness.x, mask.x);
      float maskY = smoothstep(0.0, pixel_thickness.y, mask.y);
      maskX = pow(maskX, .25);
      maskY = pow(maskY, .25);
      edge = clamp(1. - maskX * maskY, 0., 1.);

      uv = v_responsiveUV;
      if (ratio > 1.) {
        uv.y /= ratio;
      } else {
        uv.x *= ratio;
      }
      uv += .5;
      uv.y = 1. - uv.y;

      cycleWidth *= 2.;
      contOffset = 1.5;

    } else if (u_shape < 2.) {
      // circle
      vec2 shapeUV = uv - .5;
      shapeUV *= .67;
      edge = pow(clamp(3. * length(shapeUV), 0., 1.), 18.);
    } else if (u_shape < 3.) {
      // daisy
      vec2 shapeUV = uv - .5;
      shapeUV *= 1.68;

      float r = length(shapeUV) * 2.;
      float a = atan(shapeUV.y, shapeUV.x) + .2;
      r *= (1. + .05 * sin(3. * a + 2. * t));
      float f = abs(cos(a * 3.));
      edge = smoothstep(f, f + .7, r);
      edge *= edge;

      uv *= .8;
      cycleWidth *= 1.6;

    } else if (u_shape < 4.) {
      // diamond
      vec2 shapeUV = uv - .5;
      shapeUV = rotate(shapeUV, .25 * PI);
      shapeUV *= 1.42;
      shapeUV += .5;
      vec2 mask = min(shapeUV, 1. - shapeUV);
      vec2 pixel_thickness = vec2(.15);
      float maskX = smoothstep(0.0, pixel_thickness.x, mask.x);
      float maskY = smoothstep(0.0, pixel_thickness.y, mask.y);
      maskX = pow(maskX, .25);
      maskY = pow(maskY, .25);
      edge = clamp(1. - maskX * maskY, 0., 1.);
    } else if (u_shape < 5.) {
      // metaballs
      vec2 shapeUV = uv - .5;
      shapeUV *= 1.3;
      edge = 0.;
      for (int i = 0; i < 5; i++) {
        float fi = float(i);
        float speed = 1.5 + 2./3. * sin(fi * 12.345);
        float angle = -fi * 1.5;
        vec2 dir1 = vec2(cos(angle), sin(angle));
        vec2 dir2 = vec2(cos(angle + 1.57), sin(angle + 1.));
        vec2 traj = .4 * (dir1 * sin(t * speed + fi * 1.23) + dir2 * cos(t * (speed * 0.7) + fi * 2.17));
        float d = length(shapeUV + traj);
        edge += pow(1.0 - clamp(d, 0.0, 1.0), 4.0);
      }
      edge = 1. - smoothstep(.65, .9, edge);
      edge = pow(edge, 4.);
    }

    edge = mix(smoothstep(.9 - 2. * fwidth(edge), .9, edge), edge, smoothstep(0.0, 0.4, u_contour));

  }

  float opacity = 0.;
  if (u_isImage == true) {
    opacity = img.g;
    float frame = getImgFrame(v_imageUV, 0.);
    opacity *= frame;
  } else {
    opacity = 1. - smoothstep(.9 - 2. * fwidth(edge), .9, edge);
    if (u_shape < 2.) {
      edge = 1.2 * edge;
    } else if (u_shape < 5.) {
      edge = 1.8 * pow(edge, 1.5);
    }
  }

  float diagBLtoTR = rotatedUV.x - rotatedUV.y;
  float diagTLtoBR = rotatedUV.x + rotatedUV.y;

  vec3 color = vec3(0.);
  vec3 color1 = vec3(.98, 0.98, 1.);
  vec3 color2 = vec3(.1, .1, .1 + .1 * smoothstep(.7, 1.3, diagTLtoBR));

  vec2 grad_uv = uv - .5;

  float dist = length(grad_uv + vec2(0., .2 * diagBLtoTR));
  grad_uv = rotate(grad_uv, (.25 - .2 * diagBLtoTR) * PI);
  float direction = grad_uv.x;

  float bump = pow(1.8 * dist, 1.2);
  bump = 1. - bump;
  bump *= pow(uv.y, .3);


  float thin_strip_1_ratio = .12 / cycleWidth * (1. - .4 * bump);
  float thin_strip_2_ratio = .07 / cycleWidth * (1. + .4 * bump);
  float wide_strip_ratio = (1. - thin_strip_1_ratio - thin_strip_2_ratio);

  float thin_strip_1_width = cycleWidth * thin_strip_1_ratio;
  float thin_strip_2_width = cycleWidth * thin_strip_2_ratio;

  float noise = snoise(uv - t);

  edge += (1. - edge) * u_distortion * noise;

  direction += diagBLtoTR;
  direction -= 2. * noise * diagBLtoTR * (smoothstep(0., 1., edge) * (1.0 - smoothstep(0., 1., edge)));
  // u_contour range 2
  direction *= mix(1., 1. - edge, smoothstep(.5, 1., u_contour));
  direction -= 1.7 * edge * smoothstep(.5, 1., u_contour);
  direction += .2 * pow(u_contour, 4.) * (1.0 - smoothstep(0., 1., edge));

  bump *= clamp(pow(uv.y, .1), .3, 1.);
  direction *= (.1 + (1.1 - edge) * bump);

  direction *= (.4 + .6 * (1.0 - smoothstep(.5, 1., edge)));
  direction += .18 * (smoothstep(.1, .2, uv.y) * (1.0 - smoothstep(.2, .4, uv.y)));
  direction += .03 * (smoothstep(.1, .2, 1. - uv.y) * (1.0 - smoothstep(.2, .4, 1. - uv.y)));

  direction *= (.5 + .5 * pow(uv.y, 2.));
  direction *= cycleWidth;
  direction -= t;


  float colorDispersion = (1. - bump);
  colorDispersion = clamp(colorDispersion, 0., 1.);
  float dispersionRed = colorDispersion;
  dispersionRed += .03 * bump * noise;
  dispersionRed += 5. * (smoothstep(-.1, .2, uv.y) * (1.0 - smoothstep(.1, .5, uv.y))) * (smoothstep(.4, .6, bump) * (1.0 - smoothstep(.4, 1., bump)));
  dispersionRed -= diagBLtoTR;

  float dispersionBlue = colorDispersion;
  dispersionBlue *= 1.3;
  dispersionBlue += (smoothstep(0., .4, uv.y) * (1.0 - smoothstep(.1, .8, uv.y))) * (smoothstep(.4, .6, bump) * (1.0 - smoothstep(.4, .8, bump)));
  dispersionBlue -= .2 * edge;

  dispersionRed *= (u_shiftRed / 20.);
  dispersionBlue *= (u_shiftBlue / 20.);

  float blur = 0.;
  float rExtraBlur = 0.;
  float gExtraBlur = 0.;
  if (u_isImage == true) {
    float softness = 0.05 * u_softness;
    blur = softness + .5 * smoothstep(1., 10., u_repetition) * smoothstep(.0, 1., edge);
    float smallCanvasT = 1.0 - smoothstep(100., 500., min(u_resolution.x, u_resolution.y));
    blur += smallCanvasT * smoothstep(.0, 1., edge);
    rExtraBlur = softness * (0.05 + .1 * (u_shiftRed / 20.) * bump);
    gExtraBlur = softness * 0.05 / max(0.001, abs(1. - diagBLtoTR));
  } else {
    blur = u_softness / 15.;
  }

  vec3 w = vec3(thin_strip_1_width, thin_strip_2_width, wide_strip_ratio);
  w[1] -= .02 * smoothstep(.0, 1., edge + bump);
  float stripe_r = fract(direction + dispersionRed);
  float r = getColorChanges(color1.r, color2.r, stripe_r, w, blur + fwidth(stripe_r) + rExtraBlur, bump, u_colorTint.r);
  float stripe_g = fract(direction);
  float g = getColorChanges(color1.g, color2.g, stripe_g, w, blur + fwidth(stripe_g) + gExtraBlur, bump, u_colorTint.g);
  float stripe_b = fract(direction - dispersionBlue);
  float b = getColorChanges(color1.b, color2.b, stripe_b, w, blur + fwidth(stripe_b), bump, u_colorTint.b);

  color = vec3(r, g, b);
  color *= opacity;

  vec3 bgColor = u_colorBack.rgb * u_colorBack.a;
  color = color + bgColor * (1. - opacity);
  opacity = opacity + u_colorBack.a * (1. - opacity);

  ${Se}

  fragColor = vec4(color, opacity);
}
`,Do={measurePerformance:!1,workingSize:512,iterations:40};function Vr(e){let t=document.createElement("canvas"),a=t.getContext("2d"),o=typeof e=="string"&&e.startsWith("blob:");return new Promise((l,i)=>{if(!e||!a){i(new Error("Invalid file or canvas context"));return}let r=o&&fetch(e).then(u=>u.headers.get("Content-Type")),n=new Image;n.crossOrigin="anonymous";let s=performance.now();n.onload=async()=>{let u,d=await r;d?u=d==="image/svg+xml":typeof e=="string"?u=e.endsWith(".svg")||e.startsWith("data:image/svg+xml"):u=e.type==="image/svg+xml";let p=n.width||n.naturalWidth,c=n.height||n.naturalHeight;if(u){let q=p/c;p>c?(p=4096,c=4096/q):(c=4096,p=4096*q),n.width=p,n.height=c}let h=Math.min(p,c),x=Do.workingSize/h,v=Math.round(p*x),f=Math.round(c*x);Do.measurePerformance&&(console.log("[Processing Mode]"),console.log(`  Original: ${p}\xD7${c}`),console.log(`  Working: ${v}\xD7${f} (${(x*100).toFixed(1)}% scale)`),x<1&&console.log(`  Speedup: ~${Math.round(1/(x*x))}\xD7`)),t.width=p,t.height=c;let m=document.createElement("canvas");m.width=v,m.height=f;let g=m.getContext("2d");g.drawImage(n,0,0,v,f);let _=performance.now(),C=g.getImageData(0,0,v,f).data,b=new Uint8Array(v*f),z=new Uint8Array(v*f),M=0;for(let G=0,q=0;G<C.length;G+=4,q++){let ot=C[G+3]===0?0:1;b[q]=ot,M+=ot}let O=[],Y=[];for(let G=0;G<f;G++)for(let q=0;q<v;q++){let de=G*v+q;if(!b[de])continue;let ot=!1;q===0||q===v-1||G===0||G===f-1?ot=!0:ot=!b[de-1]||!b[de+1]||!b[de-v]||!b[de+v]||!b[de-v-1]||!b[de-v+1]||!b[de+v-1]||!b[de+v+1],ot?(z[de]=1,O.push(de)):Y.push(de)}Do.measurePerformance&&(console.log(`[Mask Building] Time: ${(performance.now()-_).toFixed(2)}ms`),console.log(`  Shape pixels: ${M} / ${v*f} (${(M/(v*f)*100).toFixed(1)}%)`),console.log(`  Interior pixels: ${Y.length}`),console.log(`  Boundary pixels: ${O.length}`));let k=X2(b,z,new Uint32Array(Y),new Uint32Array(O),v,f),xe=performance.now(),me=L2(k,b,z,v,f);Do.measurePerformance&&console.log(`[Poisson Solve] Time: ${(performance.now()-xe).toFixed(2)}ms`);let ye=0,Ve;for(let G=0;G<Y.length;G++){let q=Y[G];me[q]>ye&&(ye=me[q])}let St=document.createElement("canvas");St.width=v,St.height=f;let $t=St.getContext("2d"),Ze=$t.createImageData(v,f);for(let G=0;G<f;G++)for(let q=0;q<v;q++){let de=G*v+q,ot=de*4;if(!b[de])Ze.data[ot]=255,Ze.data[ot+1]=255,Ze.data[ot+2]=255,Ze.data[ot+3]=0;else{let nl=255*(1-me[de]/ye);Ze.data[ot]=nl,Ze.data[ot+1]=nl,Ze.data[ot+2]=nl,Ze.data[ot+3]=255}}$t.putImageData(Ze,0,0),a.imageSmoothingEnabled=!0,a.imageSmoothingQuality="high",a.drawImage(St,0,0,v,f,0,0,p,c);let Pe=a.getImageData(0,0,p,c),Wa=document.createElement("canvas");Wa.width=p,Wa.height=c;let Da=Wa.getContext("2d");Da.drawImage(n,0,0,p,c);let rl=Da.getImageData(0,0,p,c);for(let G=0;G<Pe.data.length;G+=4){let q=rl.data[G+3],de=Pe.data[G+3];q===0?(Pe.data[G]=255,Pe.data[G+1]=0):(Pe.data[G]=de===0?0:Pe.data[G],Pe.data[G+1]=q),Pe.data[G+2]=255,Pe.data[G+3]=255}a.putImageData(Pe,0,0),Ve=Pe,t.toBlob(G=>{if(!G){i(new Error("Failed to create PNG blob"));return}if(Do.measurePerformance){let q=performance.now()-s;if(console.log(`[Total Processing Time] ${q.toFixed(2)}ms`),x<1){let de=q*Math.pow(p*c/(v*f),1.5);console.log(`[Estimated time at full resolution] ~${de.toFixed(0)}ms`),console.log(`[Time saved] ~${(de-q).toFixed(0)}ms (${Math.round(de/q)}\xD7 faster)`)}}l({imageData:Ve,pngBlob:G})},"image/png")},n.onerror=()=>i(new Error("Failed to load image")),n.src=typeof e=="string"?e:URL.createObjectURL(e)})}function X2(e,t,a,o,l,i){let r=a.length,n=new Int32Array(r*4);for(let s=0;s<r;s++){let u=a[s],d=u%l,p=Math.floor(u/l);n[s*4+0]=d<l-1&&e[u+1]?u+1:-1,n[s*4+1]=d>0&&e[u-1]?u-1:-1,n[s*4+2]=p>0&&e[u-l]?u-l:-1,n[s*4+3]=p<i-1&&e[u+l]?u+l:-1}return{interiorPixels:a,boundaryPixels:o,pixelCount:r,neighborIndices:n}}function L2(e,t,a,o,l){let i=Do.iterations,r=.01,n=new Float32Array(o*l),{interiorPixels:s,neighborIndices:u,pixelCount:d}=e,p=performance.now(),c=1.9,h=[],y=[];for(let x=0;x<d;x++){let v=s[x],f=v%o,m=Math.floor(v/o);(f+m)%2===0?h.push(x):y.push(x)}for(let x=0;x<i;x++){for(let v of h){let f=s[v],m=u[v*4+0],g=u[v*4+1],_=u[v*4+2],S=u[v*4+3],C=0;m>=0&&(C+=n[m]),g>=0&&(C+=n[g]),_>=0&&(C+=n[_]),S>=0&&(C+=n[S]);let b=(r+C)/4;n[f]=c*b+(1-c)*n[f]}for(let v of y){let f=s[v],m=u[v*4+0],g=u[v*4+1],_=u[v*4+2],S=u[v*4+3],C=0;m>=0&&(C+=n[m]),g>=0&&(C+=n[g]),_>=0&&(C+=n[_]),S>=0&&(C+=n[S]);let b=(r+C)/4;n[f]=c*b+(1-c)*n[f]}}if(Do.measurePerformance){let x=performance.now()-p;console.log(`[Optimized Poisson Solver (SOR \u03C9=${c})]`),console.log(`  Working size: ${o}\xD7${l}`),console.log(`  Iterations: ${i}`),console.log(`  Time: ${x.toFixed(2)}ms`),console.log(`  Interior pixels processed: ${d}`),console.log(`  Speed: ${(i*d/(x*1e3)).toFixed(2)} Mpixels/sec`)}return n}var vu={none:0,circle:1,daisy:2,diamond:3,metaballs:4};var _u=`#version 300 es
precision mediump float;

uniform vec4 u_colorFront;
uniform vec4 u_colorBack;
uniform float u_radius;
uniform float u_contrast;

uniform sampler2D u_image;
uniform float u_imageAspectRatio;

uniform float u_size;
uniform float u_grainMixer;
uniform float u_grainOverlay;
uniform float u_grainSize;
uniform float u_grid;
uniform bool u_originalColors;
uniform bool u_inverted;
uniform float u_type;

in vec2 v_imageUV;

out vec4 fragColor;

vec4 sampleImage(vec2 uv) {
  vec4 image = texture(u_image, uv);
  image.rgb /= max(image.a, .0001);
  return image;
}

${R}
${oe}
${ke}

float valueNoise(vec2 st) {
  vec2 i = floor(st);
  vec2 f = fract(st);
  float a = hash21(i);
  float b = hash21(i + vec2(1.0, 0.0));
  float c = hash21(i + vec2(0.0, 1.0));
  float d = hash21(i + vec2(1.0, 1.0));
  vec2 u = f * f * (3.0 - 2.0 * f);
  float x1 = mix(a, b, u.x);
  float x2 = mix(c, d, u.x);
  return mix(x1, x2, u.y);
}

float lst(float edge0, float edge1, float x) {
  return clamp((x - edge0) / (edge1 - edge0), 0.0, 1.0);
}

float sst(float edge0, float edge1, float x) {
  return smoothstep(edge0, edge1, x);
}

float getCircle(vec2 uv, float r, float baseR) {
  r = mix(.25 * baseR, 0., r);
  float d = length(uv - .5);
  float aa = fwidth(d);
  return 1. - smoothstep(r - aa, r + aa, d);
}

float getCell(vec2 uv) {
  float insideX = step(0.0, uv.x) * (1.0 - step(1.0, uv.x));
  float insideY = step(0.0, uv.y) * (1.0 - step(1.0, uv.y));
  return insideX * insideY;
}

float getCircleWithHole(vec2 uv, float r, float baseR) {
  float cell = getCell(uv);

  r = mix(.75 * baseR, 0., r);
  float rMod = mod(r, .5);

  float d = length(uv - .5);
  float aa = fwidth(d);
  float circle = 1. - smoothstep(rMod - aa, rMod + aa, d);
  if (r < .5) {
    return circle;
  } else {
    return cell - circle;
  }
}

float getGooeyBall(vec2 uv, float r, float baseR) {
  float d = length(uv - .5);
  float sizeRadius = .3;
  if (u_grid == 1.) {
    sizeRadius = .42;
  }
  sizeRadius = mix(sizeRadius * baseR, 0., r);
  d = 1. - sst(0., sizeRadius, d);

  d = pow(d, 2. + baseR);
  return d;
}

float getSoftBall(vec2 uv, float r, float baseR) {
  float d = length(uv - .5);
  float sizeRadius = clamp(baseR, 0., 1.);
  sizeRadius = mix(.5 * sizeRadius, 0., r);
  d = 1. - lst(0., sizeRadius, d);
  float powRadius = 1. - lst(0., 2., baseR);
  d = pow(d, 4. + 3. * powRadius);
  return d;
}

float getUvFrame(vec2 uv, vec2 pad) {
  float aa = 0.0001;

  float left   = smoothstep(-pad.x, -pad.x + aa, uv.x);
  float right  = smoothstep(1.0 + pad.x, 1.0 + pad.x - aa, uv.x);
  float bottom = smoothstep(-pad.y, -pad.y + aa, uv.y);
  float top    = smoothstep(1.0 + pad.y, 1.0 + pad.y - aa, uv.y);

  return left * right * bottom * top;
}

float sigmoid(float x, float k) {
  return 1.0 / (1.0 + exp(-k * (x - 0.5)));
}

float getLumAtPx(vec2 uv, float contrast) {
  vec4 tex = sampleImage(uv);
  vec3 color = vec3(
  sigmoid(tex.r, contrast),
  sigmoid(tex.g, contrast),
  sigmoid(tex.b, contrast)
  );
  float lum = dot(vec3(0.2126, 0.7152, 0.0722), color);
  lum = mix(1., lum, tex.a);
  lum = u_inverted ? (1. - lum) : lum;
  return lum;
}

float getLumBall(vec2 p, vec2 pad, vec2 inCellOffset, float contrast, float baseR, float stepSize, out vec4 ballColor) {
  p += inCellOffset;
  vec2 uv_i = floor(p);
  vec2 uv_f = fract(p);
  vec2 samplingUV = (uv_i + .5 - inCellOffset) * pad + vec2(.5);
  float outOfFrame = getUvFrame(samplingUV, pad * stepSize);

  float lum = getLumAtPx(samplingUV, contrast);
  ballColor = texture(u_image, samplingUV);
  ballColor *= outOfFrame;

  float ball = 0.;
  if (u_type == 0.) {
    // classic
    ball = getCircle(uv_f, lum, baseR);
  } else if (u_type == 1.) {
    // gooey
    ball = getGooeyBall(uv_f, lum, baseR);
  } else if (u_type == 2.) {
    // holes
    ball = getCircleWithHole(uv_f, lum, baseR);
  } else if (u_type == 3.) {
    // soft
    ball = getSoftBall(uv_f, lum, baseR);
  }

  return ball * outOfFrame;
}


void main() {

  float stepMultiplier = 1.;
  if (u_type == 0.) {
    // classic
    stepMultiplier = 2.;
  } else if (u_type == 1. || u_type == 3.) {
    // gooey & soft
    stepMultiplier = 6.;
  }

  float cellsPerSide = mix(300., 7., pow(u_size, .7));
  if (u_size > 1.) {
    cellsPerSide = 7. / u_size;
  }
  cellsPerSide /= stepMultiplier;
  float cellSizeY = 1. / cellsPerSide;
  vec2 pad = cellSizeY * vec2(1. / u_imageAspectRatio, 1.);
  if (u_type == 1. && u_grid == 1.) {
    // gooey diagonal grid works differently
    pad *= .7;
  }

  vec2 uv = v_imageUV;
  uv -= vec2(.5);
  uv /= pad;

  float contrast = mix(0., 15., pow(u_contrast, 1.5));
  float baseRadius = u_radius;
  if (u_originalColors == true) {
    contrast = mix(.1, 4., pow(u_contrast, 2.));
    baseRadius = 2. * pow(.5 * u_radius, .3);
  }

  float totalShape = 0.;
  vec3 totalColor = vec3(0.);
  float totalOpacity = 0.;

  vec4 ballColor;
  float shape;
  float stepSize = 1. / stepMultiplier;
  for (float x = -0.5; x < 0.5; x += stepSize) {
    for (float y = -0.5; y < 0.5; y += stepSize) {
      vec2 offset = vec2(x, y);

      if (u_grid == 1.) {
        float rowIndex = floor((y + .5) / stepSize);
        float colIndex = floor((x + .5) / stepSize);
        if (stepSize == 1.) {
          rowIndex = floor(uv.y + y + 1.);
          if (u_type == 1.) {
            colIndex = floor(uv.x + x + 1.);
          }
        }
        if (u_type == 1.) {
          if (mod(rowIndex + colIndex, 2.) == 1.) {
            continue;
          }
        } else {
          if (mod(rowIndex, 2.) == 1.) {
            offset.x += .5 * stepSize;
          }
        }
      }

      shape = getLumBall(uv, pad, offset, contrast, baseRadius, stepSize, ballColor);
      totalColor   += ballColor.rgb * shape;
      totalShape   += shape;
      totalOpacity += shape;
    }
  }

  const float eps = 1e-4;

  totalColor /= max(totalShape, eps);
  totalOpacity /= max(totalShape, eps);

  float finalShape = 0.;
  if (u_type == 0.) {
    finalShape = min(1., totalShape);
  } else if (u_type == 1.) {
    float aa = fwidth(totalShape);
    float th = .5;
    finalShape = smoothstep(th - aa, th + aa, totalShape);
  } else if (u_type == 2.) {
    finalShape = min(1., totalShape);
  } else if (u_type == 3.) {
    finalShape = totalShape;
  }

  float grainDensity = u_grainSize <= 1. ? mix(2000., 200., u_grainSize) : 200. / (u_grainSize * u_grainSize);
  vec2 grainSize = grainDensity * vec2(1., 1. / u_imageAspectRatio);
  vec2 grainUV = v_imageUV - .5;
  grainUV *= grainSize;
  grainUV += .5;
  if (u_grainMixer > 0.) {
    float grainMixer = min(u_grainMixer, 1.);
    float grainReach = .3 * max(u_grainMixer - 1., 0.);
    float grain = valueNoise(grainUV);
    grain = smoothstep(.55 - grainReach, .7 + .2 * grainMixer - grainReach, grain);
    grain *= grainMixer;
    finalShape = mix(finalShape, 0., grain);
  }

  vec3 color = vec3(0.);
  float opacity = 0.;

  if (u_originalColors == true) {
    color = totalColor * finalShape;
    opacity = totalOpacity * finalShape;

    vec3 bgColor = u_colorBack.rgb * u_colorBack.a;
    color = color + bgColor * (1. - opacity);
    opacity = opacity + u_colorBack.a * (1. - opacity);
  } else {
    vec3 fgColor = u_colorFront.rgb * u_colorFront.a;
    float fgOpacity = u_colorFront.a;
    vec3 bgColor = u_colorBack.rgb * u_colorBack.a;
    float bgOpacity = u_colorBack.a;

    color = fgColor * finalShape;
    opacity = fgOpacity * finalShape;
    color += bgColor * (1. - opacity);
    opacity += bgOpacity * (1. - opacity);
  }

  if (u_grainOverlay > 0.) {
    float grainOverlay = valueNoise(rotate(grainUV, 1.) + vec2(3.));
    grainOverlay = mix(grainOverlay, valueNoise(rotate(grainUV, 2.) + vec2(-1.)), .5);
    grainOverlay = pow(grainOverlay, 1.3);

    float grainOverlayV = grainOverlay * 2. - 1.;
    vec3 grainOverlayColor = vec3(step(0., grainOverlayV));
    float grainOverlayStrength = (u_grainOverlay <= 1. ? u_grainOverlay : sqrt(u_grainOverlay)) * abs(grainOverlayV);
    grainOverlayStrength = pow(grainOverlayStrength, .8);
    color = mix(color, grainOverlayColor, min(1., .5 * grainOverlayStrength));

    opacity += .5 * grainOverlayStrength;
  }
  opacity = clamp(opacity, 0., 1.);

  fragColor = vec4(color, opacity);
}
`,xu={classic:0,gooey:1,holes:2,soft:3},yu={square:0,hex:1};var Su=`#version 300 es
precision mediump float;

uniform sampler2D u_image;
uniform float u_imageAspectRatio;

uniform vec4 u_colorBack;
uniform vec4 u_colorC;
uniform vec4 u_colorM;
uniform vec4 u_colorY;
uniform vec4 u_colorK;
uniform float u_size;
uniform float u_contrast;
uniform float u_grainSize;
uniform float u_grainMixer;
uniform float u_grainOverlay;
uniform float u_gridNoise;
uniform float u_softness;
uniform float u_floodC;
uniform float u_floodM;
uniform float u_floodY;
uniform float u_floodK;
uniform float u_gainC;
uniform float u_gainM;
uniform float u_gainY;
uniform float u_gainK;
uniform float u_type;
uniform sampler2D u_noiseTexture;

in vec2 v_imageUV;
out vec4 fragColor;

vec4 sampleImage(vec2 uv) {
  vec4 image = texture(u_image, uv);
  image.rgb /= max(image.a, .0001);
  return image;
}

const float shiftC = -.5;
const float shiftM = -.25;
const float shiftY = .2;
const float shiftK = 0.;

// Precomputed sin/cos for rotation angles (15\xB0, 75\xB0, 0\xB0, 45\xB0)
const float cosC = 0.9659258;  const float sinC = 0.2588190;   // 15\xB0
const float cosM = 0.2588190;  const float sinM = 0.9659258;   // 75\xB0
const float cosY = 1.0;        const float sinY = 0.0;         // 0\xB0
const float cosK = 0.7071068;  const float sinK = 0.7071068;   // 45\xB0

${R}

vec2 randomRG(vec2 p) {
  vec2 uv = floor(p) / 100. + .5;
  return texture(u_noiseTexture, fract(uv)).rg;
}
vec3 hash23(vec2 p) {
  vec3 p3 = fract(vec3(p.xyx) * vec3(0.3183099, 0.3678794, 0.3141592)) + 0.1;
  p3 += dot(p3, p3.yzx + 19.19);
  return fract(vec3(p3.x * p3.y, p3.y * p3.z, p3.z * p3.x));
}

float sst(float edge0, float edge1, float x) {
  return smoothstep(edge0, edge1, x);
}

vec3 valueNoise3(vec2 st) {
  vec2 i = floor(st);
  vec2 f = fract(st);
  vec3 a = hash23(i);
  vec3 b = hash23(i + vec2(1.0, 0.0));
  vec3 c = hash23(i + vec2(0.0, 1.0));
  vec3 d = hash23(i + vec2(1.0, 1.0));
  vec2 u = f * f * (3.0 - 2.0 * f);
  vec3 x1 = mix(a, b, u.x);
  vec3 x2 = mix(c, d, u.x);
  return mix(x1, x2, u.y);
}

float getUvFrame(vec2 uv, vec2 pad) {
  float left   = smoothstep(-pad.x, 0., uv.x);
  float right  = smoothstep(1. + pad.x, 1., uv.x);
  float bottom = smoothstep(-pad.y, 0., uv.y);
  float top    = smoothstep(1. + pad.y, 1., uv.y);

  return left * right * bottom * top;
}

vec4 RGBAtoCMYK(vec4 rgba) {
  float k = 1. - max(max(rgba.r, rgba.g), rgba.b);
  float denom = 1. - k;
  vec3 cmy = vec3(0.);
  if (denom > 1e-5) {
    cmy = (1. - rgba.rgb - vec3(k)) / denom;
  }
  return vec4(cmy, k) * rgba.a;
}

vec3 applyContrast(vec3 rgb) {
  return clamp((rgb - 0.5) * u_contrast + 0.5, 0.0, 1.0);
}

// Single-component CMYK extractors with contrast built-in, alpha-aware
float getCyan(vec4 rgba) {
  vec3 c = clamp((rgba.rgb - 0.5) * u_contrast + 0.5, 0.0, 1.0);
  float maxRGB = max(max(c.r, c.g), c.b);
  return (maxRGB > 1e-5 ? (maxRGB - c.r) / maxRGB : 0.) * rgba.a;
}
float getMagenta(vec4 rgba) {
  vec3 c = clamp((rgba.rgb - 0.5) * u_contrast + 0.5, 0.0, 1.0);
  float maxRGB = max(max(c.r, c.g), c.b);
  return (maxRGB > 1e-5 ? (maxRGB - c.g) / maxRGB : 0.) * rgba.a;
}
float getYellow(vec4 rgba) {
  vec3 c = clamp((rgba.rgb - 0.5) * u_contrast + 0.5, 0.0, 1.0);
  float maxRGB = max(max(c.r, c.g), c.b);
  return (maxRGB > 1e-5 ? (maxRGB - c.b) / maxRGB : 0.) * rgba.a;
}
float getBlack(vec4 rgba) {
  vec3 c = clamp((rgba.rgb - 0.5) * u_contrast + 0.5, 0.0, 1.0);
  return (1. - max(max(c.r, c.g), c.b)) * rgba.a;
}

vec2 cellCenterPos(vec2 uv, vec2 cellOffset, float channelIdx) {
  vec2 cellCenter = floor(uv) + .5 + cellOffset;
  return cellCenter + (randomRG(cellCenter + channelIdx * 50.) - .5) * u_gridNoise;
}

vec2 gridToImageUV(vec2 cellCenter, float cosA, float sinA, float shift, vec2 pad) {
  vec2 uvGrid = mat2(cosA, -sinA, sinA, cosA) * (cellCenter - shift);
  return uvGrid * pad + 0.5;
}

void colorMask(vec2 pos, vec2 cellCenter, float rad, float transparency, float grain, float channelAddon, float channelgain, float generalComp, bool isJoined, inout float outMask) {
  float dist = length(pos - cellCenter);

  float radius = rad;
  radius *= (1. + generalComp);
  radius += (.15 + channelgain * radius);
  radius = max(0., radius);
  radius = mix(0., radius, transparency);
  radius += channelAddon;
  radius *= (1. - grain);
  radius = max(radius, 1e-4);

  float mask = 1. - sst(0., radius, dist);
  if (isJoined) {
    // ink or sharp (joined)
    mask = pow(mask, 1.2);
  } else {
    // dots (separate)
    mask = sst(.5 - .5 * u_softness, .51 + .49 * u_softness, mask);
  }

  mask *= mix(1., mix(.5, 1., 1.5 * radius), u_softness);
  outMask += mask;
}

vec3 applyInk(vec3 paper, vec3 inkColor, float cov) {
  vec3 inkEffect = mix(vec3(1.0), inkColor, clamp(cov, 0.0, 1.0));
  return paper * inkEffect;
}

void main() {
  vec2 uv = v_imageUV;

  float cellsPerSide = mix(400.0, 7.0, pow(u_size, 0.7));
  if (u_size > 1.) {
    cellsPerSide = 7. / u_size;
  }
  float cellSizeY = 1.0 / cellsPerSide;
  vec2 pad = cellSizeY * vec2(1.0 / u_imageAspectRatio, 1.0);
  vec2 uvGrid = (uv - .5) / pad;
  float insideImageBox = getUvFrame(uv, pad);

  float generalComp = .1 * u_softness + .1 * u_gridNoise + .1 * (1. - step(0.5, u_type)) * (1.5 - u_softness);

  vec2 uvC = mat2(cosC, sinC, -sinC, cosC) * uvGrid + shiftC;
  vec2 uvM = mat2(cosM, sinM, -sinM, cosM) * uvGrid + shiftM;
  vec2 uvY = mat2(cosY, sinY, -sinY, cosY) * uvGrid + shiftY;
  vec2 uvK = mat2(cosK, sinK, -sinK, cosK) * uvGrid + shiftK;

  float grainDensity = u_grainSize <= 1. ? mix(2000., 200., u_grainSize) : 200. / (u_grainSize * u_grainSize);
  vec2 grainSize = grainDensity * vec2(1., 1. / u_imageAspectRatio);
  vec2 grainUV = (v_imageUV - .5) * grainSize + .5;
  // shared by the grain mixer and the grain overlay, skip it when neither is on
  vec3 noiseValues = vec3(0.);
  if (u_grainMixer > 0. || u_grainOverlay > 0.) {
    noiseValues = valueNoise3(grainUV);
  }
  float grain = sst(.55, 1., noiseValues.r);
  grain *= u_grainMixer;

  vec4 outMask = vec4(0.);
  bool isJoined = u_type > 0.5;

  if (u_type < 1.5) {
    // dots or ink: per-cell color sampling
    for (int dy = -1; dy <= 1; dy++) {
      for (int dx = -1; dx <= 1; dx++) {
        vec2 cellOffset = vec2(float(dx), float(dy));

        vec2 cellCenterC = cellCenterPos(uvC, cellOffset, 0.);
        vec4 texC = sampleImage(gridToImageUV(cellCenterC, cosC, sinC, shiftC, pad));
        colorMask(uvC, cellCenterC, getCyan(texC), insideImageBox * texC.a, grain, u_floodC, u_gainC, generalComp, isJoined, outMask[0]);

        vec2 cellCenterM = cellCenterPos(uvM, cellOffset, 1.);
        vec4 texM = sampleImage(gridToImageUV(cellCenterM, cosM, sinM, shiftM, pad));
        colorMask(uvM, cellCenterM, getMagenta(texM), insideImageBox * texM.a, grain, u_floodM, u_gainM, generalComp, isJoined, outMask[1]);

        vec2 cellCenterY = cellCenterPos(uvY, cellOffset, 2.);
        vec4 texY = sampleImage(gridToImageUV(cellCenterY, cosY, sinY, shiftY, pad));
        colorMask(uvY, cellCenterY, getYellow(texY), insideImageBox * texY.a, grain, u_floodY, u_gainY, generalComp, isJoined, outMask[2]);

        vec2 cellCenterK = cellCenterPos(uvK, cellOffset, 3.);
        vec4 texK = sampleImage(gridToImageUV(cellCenterK, cosK, sinK, shiftK, pad));
        colorMask(uvK, cellCenterK, getBlack(texK), insideImageBox * texK.a, grain, u_floodK, u_gainK, generalComp, isJoined, outMask[3]);
      }
    }
  } else {
    // sharp: direct px color sampling
    vec4 tex = sampleImage(uv);
    tex.rgb = applyContrast(tex.rgb);
    insideImageBox *= tex.a;
    vec4 cmykOriginal = RGBAtoCMYK(tex);
    for (int dy = -1; dy <= 1; dy++) {
      for (int dx = -1; dx <= 1; dx++) {
        vec2 cellOffset = vec2(float(dx), float(dy));

        colorMask(uvC, cellCenterPos(uvC, cellOffset, 0.), cmykOriginal.x, insideImageBox, grain, u_floodC, u_gainC, generalComp, isJoined, outMask[0]);
        colorMask(uvM, cellCenterPos(uvM, cellOffset, 1.), cmykOriginal.y, insideImageBox, grain, u_floodM, u_gainM, generalComp, isJoined, outMask[1]);
        colorMask(uvY, cellCenterPos(uvY, cellOffset, 2.), cmykOriginal.z, insideImageBox, grain, u_floodY, u_gainY, generalComp, isJoined, outMask[2]);
        colorMask(uvK, cellCenterPos(uvK, cellOffset, 3.), cmykOriginal.w, insideImageBox, grain, u_floodK, u_gainK, generalComp, isJoined, outMask[3]);
      }
    }
  }

  float shape;

  float C = outMask[0];
  float M = outMask[1];
  float Y = outMask[2];
  float K = outMask[3];

  if (isJoined) {
    // ink or sharp: apply threshold for joined dots
    float th = .5;
    float sLeft = th * u_softness;
    float sRight = (1. - th) * u_softness + .01;
    C = smoothstep(th - sLeft - fwidth(C), th + sRight, C);
    M = smoothstep(th - sLeft - fwidth(M), th + sRight, M);
    Y = smoothstep(th - sLeft - fwidth(Y), th + sRight, Y);
    K = smoothstep(th - sLeft - fwidth(K), th + sRight, K);
  }

  C *= u_colorC.a;
  M *= u_colorM.a;
  Y *= u_colorY.a;
  K *= u_colorK.a;

  vec3 ink = vec3(1.);
  ink = applyInk(ink, u_colorK.rgb, K);
  ink = applyInk(ink, u_colorC.rgb, C);
  ink = applyInk(ink, u_colorM.rgb, M);
  ink = applyInk(ink, u_colorY.rgb, Y);

  shape = clamp(max(max(C, M), max(Y, K)), 0., 1.);

  vec3 color = u_colorBack.rgb * u_colorBack.a;

  float opacity = u_colorBack.a;
  color = mix(color, ink, shape);
  opacity += shape;
  opacity = clamp(opacity, 0., 1.);

  if (u_grainOverlay > 0.) {
    float grainOverlay = mix(noiseValues.g, noiseValues.b, .5);
    grainOverlay = pow(grainOverlay, 1.3);

    float grainOverlayV = grainOverlay * 2. - 1.;
    vec3 grainOverlayColor = vec3(step(0., grainOverlayV));
    float grainOverlayStrength = (u_grainOverlay <= 1. ? u_grainOverlay : sqrt(u_grainOverlay)) * abs(grainOverlayV);
    grainOverlayStrength = pow(grainOverlayStrength, .8);
    color = mix(color, grainOverlayColor, min(1., .5 * grainOverlayStrength));

    opacity += .5 * grainOverlayStrength;
    opacity = clamp(opacity, 0., 1.);
  }

  fragColor = vec4(color, opacity);
}
`,bu={dots:0,ink:1,sharp:2};var Au={maxColorCount:6},Cu=`#version 300 es
precision mediump float;

in mediump vec2 v_imageUV;
in mediump vec2 v_objectUV;
in mediump vec2 v_responsiveUV;
in mediump vec2 v_responsiveBoxGivenSize;

out vec4 fragColor;

uniform sampler2D u_image;
uniform float u_shape;
uniform bool u_isImage;

uniform float u_time;
uniform vec4 u_colors[${Au.maxColorCount}];
uniform float u_colorsCount;
uniform vec4 u_colorBack;
uniform vec4 u_colorInner;
uniform float u_innerDistortion;
uniform float u_outerDistortion;
uniform float u_outerGlow;
uniform float u_innerGlow;
uniform float u_offset;
uniform float u_angle;
uniform float u_size;

${R}
${oe}

// 9x9 Gaussian blur on R and G channels
vec2 gaussBlur9x9RG(sampler2D tex, vec2 uv, float radius) {
  vec2 texel = 1.0 / vec2(textureSize(tex, 0));
  vec2 r = max(radius, 0.0) * texel;
  // Pascal's row 8: sum = 256, 2D norm = 65536
  const float k[9] = float[9](1.0, 8.0, 28.0, 56.0, 70.0, 56.0, 28.0, 8.0, 1.0);
  vec2 sum = vec2(0.0);

  for (int j = -4; j <= 4; ++j) {
    float wy = k[j + 4];
    for (int i = -4; i <= 4; ++i) {
      float w = k[i + 4] * wy;
      vec2 off = vec2(float(i) * r.x, float(j) * r.y);
      sum += w * texture(tex, uv + off).rg;
    }
  }

  return sum / 65536.0;
}

float sst(float a, float b, float x) {
  return smoothstep(a, b, x);
}

void main() {
  float time = u_time;

  float roundness = 0.;
  float imgAlpha = 0.;

  if (u_isImage == true) {
    // Image sampling (UV scaled inward to account for padding)
    vec2 imageUV = v_imageUV;
    imageUV -= .5;
    imageUV *= .95;
    imageUV += .5;

    // Blurred image: x = roundness, y = alpha
    vec2 blurred = gaussBlur9x9RG(u_image, imageUV, 10.);
    roundness = 1. - blurred.x;
    vec2 texelA = 1.0 / vec2(textureSize(u_image, 0));
    const float k3[3] = float[3](1.0, 2.0, 1.0);
    for (int j = -1; j <= 1; ++j) {
      for (int i = -1; i <= 1; ++i) {
        imgAlpha += k3[i + 1] * k3[j + 1] * texture(u_image, imageUV + vec2(float(i) * texelA.x, float(j) * texelA.y)).g;
      }
    }
    imgAlpha /= 16.0;
  } else {
    vec2 uv = v_objectUV + .5;
    uv.y = 1. - uv.y;
    float edge = 0.;

    if (u_shape < 1.) {
      // full-fill on canvas
      vec2 borderUV = v_responsiveUV + .5;
      vec2 mask = min(borderUV, 1. - borderUV);
      vec2 pixel_thickness = min(250. / v_responsiveBoxGivenSize, vec2(.5));
      float maskX = smoothstep(0.0, pixel_thickness.x, mask.x);
      float maskY = smoothstep(0.0, pixel_thickness.y, mask.y);
      maskX = pow(maskX, .25);
      maskY = pow(maskY, .25);
      edge = clamp(1. - maskX * maskY, 0., 1.);
    } else if (u_shape < 2.) {
      // circle
      vec2 shapeUV = uv - .5;
      shapeUV *= .67;
      edge = pow(clamp(3. * length(shapeUV), 0., 1.), 18.);
    } else if (u_shape < 3.) {
      // daisy
      vec2 shapeUV = uv - .5;
      shapeUV *= 1.68;

      float r = length(shapeUV) * 2.;
      float a = atan(shapeUV.y, shapeUV.x) + .2;
      r *= (1. + .05 * sin(3. * a + 2. * time));
      float f = abs(cos(a * 3.));
      edge = smoothstep(f, f + .7, r);
      edge *= edge;
    } else if (u_shape < 4.) {
      // diamond
      vec2 shapeUV = uv - .5;
      shapeUV = rotate(shapeUV, .25 * PI);
      shapeUV *= 1.42;
      shapeUV += .5;
      vec2 mask = min(shapeUV, 1. - shapeUV);
      vec2 pixel_thickness = vec2(.15);
      float maskX = smoothstep(0.0, pixel_thickness.x, mask.x);
      float maskY = smoothstep(0.0, pixel_thickness.y, mask.y);
      maskX = pow(maskX, .25);
      maskY = pow(maskY, .25);
      edge = clamp(1. - maskX * maskY, 0., 1.);
    } else if (u_shape < 5.) {
      // metaballs
      vec2 shapeUV = uv - .5;
      shapeUV *= 1.3;
      edge = 0.;
      for (int i = 0; i < 5; i++) {
        float fi = float(i);
        float speed = 1.5 + 2./3. * sin(fi * 12.345);
        float angle = -fi * 1.5;
        vec2 dir1 = vec2(cos(angle), sin(angle));
        vec2 dir2 = vec2(cos(angle + 1.57), sin(angle + 1.));
        vec2 traj = .4 * (dir1 * sin(time * speed + fi * 1.23) + dir2 * cos(time * (speed * 0.7) + fi * 2.17));
        float d = length(shapeUV + traj);
        edge += pow(1.0 - clamp(d, 0.0, 1.0), 4.0);
      }
      edge = 1. - smoothstep(.65, .9, edge);
      edge = pow(edge, 4.);
    }

    imgAlpha = 1. - smoothstep(.9 - 2. * fwidth(edge), .9, edge);
    roundness = 1. - edge;
  }

// Smoke UV setup
  vec2 smokeUV = v_objectUV;
  smokeUV = rotate(smokeUV, u_angle * PI / 180.);
  smokeUV *= u_size <= 1. ? mix(4., 1., u_size) : 1. / u_size;

  // Two swirl paths: inner (shape-masked) and outer (free), each with independent distortion
  vec2 innerUV = smokeUV;
  vec2 outerUV = smokeUV;

  // Vertical displacement \u2014 applied independently to inner and outer
  innerUV.y += u_innerDistortion * (1. - sst(0., 1., length(.4 * innerUV)));
  innerUV.y -= .4 * u_innerDistortion;
  innerUV.y += .7 * u_offset * roundness;

  outerUV.y += u_outerDistortion * (1. - sst(0., 1., length(.4 * outerUV)));
  outerUV.y -= .4 * u_outerDistortion;

  float innerSwirl = u_innerDistortion * roundness;
  float outerSwirl = u_outerDistortion;

  for (int i = 1; i < 5; i++) {
    float fi = float(i);

    float stretchIn = max(length(dFdx(innerUV)), length(dFdy(innerUV)));
    float dampenIn = 1. / (1. + stretchIn * 8.);
    float sIn = innerSwirl * dampenIn;
    innerUV.x += sIn / fi * cos(time + fi * 2.9 * innerUV.y);
    innerUV.y += sIn / fi * cos(time + fi * 1.5 * innerUV.x);

    float stretchOut = max(length(dFdx(outerUV)), length(dFdy(outerUV)));
    float dampenOut = 1. / (1. + stretchOut * 8.);
    float sOut = outerSwirl * dampenOut;
    outerUV.x += sOut / fi * cos(time + fi * 2.9 * outerUV.y);
    outerUV.y += sOut / fi * cos(time + fi * 1.5 * outerUV.x);
  }

  // Smoke shapes from swirl fields
  float innerShape = exp(-1.5 * dot(innerUV, innerUV));
  float outerShape = exp(-1.5 * dot(outerUV, outerUV));

  // Visibility masks
  float outerMask = pow(u_outerGlow, 2.) * (1. - imgAlpha);
  float innerMask = (.01 + .99 * u_innerGlow) * imgAlpha;

  innerShape *= innerMask;
  outerShape *= outerMask;

  // Color gradient
  float mixer = (innerShape + outerShape) * u_colorsCount;
  vec4 gradient = u_colors[0];
  gradient.rgb *= gradient.a;

  float smokeMask = 0.;
  for (int i = 1; i < ${Au.maxColorCount+1}; i++) {
    if (i > int(u_colorsCount)) break;

    float m = sst(0., 1., clamp(mixer - float(i - 1), 0., 1.));
    if (i == 1) smokeMask = m;

    vec4 c = u_colors[i - 1];
    c.rgb *= c.a;
    gradient = mix(gradient, c, m);
  }

  // Compositing (premultiplied alpha, front-to-back)
  vec3 color = gradient.rgb * smokeMask;
  float opacity = gradient.a * smokeMask;

  float innerOpacity = u_colorInner.a * imgAlpha;
  vec3 innerColor = u_colorInner.rgb * innerOpacity;
  color += innerColor * (1.0 - opacity);
  opacity += innerOpacity * (1.0 - opacity);

  vec3 backColor = u_colorBack.rgb * u_colorBack.a;
  color += backColor * (1.0 - opacity);
  opacity += u_colorBack.a * (1.0 - opacity);

  fragColor = vec4(color, opacity);
}
`,Ro={measurePerformance:!1,workingSize:512,iterations:32};function Nr(e){let t=document.createElement("canvas"),a=t.getContext("2d"),o=typeof e=="string"&&e.startsWith("blob:");return new Promise((l,i)=>{if(!e||!a){i(new Error("Invalid file or canvas context"));return}let r=o&&fetch(e).then(u=>u.headers.get("Content-Type")),n=new Image;n.crossOrigin="anonymous";let s=performance.now();n.onload=async()=>{let u,d=await r;d?u=d==="image/svg+xml":typeof e=="string"?u=e.endsWith(".svg")||e.startsWith("data:image/svg+xml"):u=e.type==="image/svg+xml";let p=n.width||n.naturalWidth,c=n.height||n.naturalHeight;if(u){let pe=p/c;p>c?(p=4096,c=4096/pe):(c=4096,p=4096*pe),n.width=p,n.height=c}let h=Math.min(p,c),x=Ro.workingSize/h,v=Math.round(p*x),f=Math.round(c*x);Ro.measurePerformance&&(console.log("[Processing Mode]"),console.log(`  Original: ${p}\xD7${c}`),console.log(`  Working: ${v}\xD7${f} (${(x*100).toFixed(1)}% scale)`),x<1&&console.log(`  Speedup: ~${Math.round(1/(x*x))}\xD7`)),t.width=p,t.height=c;let m=.025,g=Math.ceil(v*m),_=Math.ceil(f*m),S=v-2*g,C=f-2*_,b=document.createElement("canvas");b.width=v,b.height=f;let z=b.getContext("2d");z.drawImage(n,g,_,S,C);let M=performance.now(),Y=z.getImageData(0,0,v,f).data,k=new Uint8Array(v*f),xe=new Uint8Array(v*f),me=0;for(let Z=0,pe=0;Z<Y.length;Z+=4,pe++){let zt=Y[Z+3]===0?0:1;k[pe]=zt,me+=zt}let ye=[],Ve=[];for(let Z=0;Z<f;Z++)for(let pe=0;pe<v;pe++){let Be=Z*v+pe;if(!k[Be])continue;let zt=!1;pe===0||pe===v-1||Z===0||Z===f-1?zt=!0:zt=!k[Be-1]||!k[Be+1]||!k[Be-v]||!k[Be+v]||!k[Be-v-1]||!k[Be-v+1]||!k[Be+v-1]||!k[Be+v+1],zt?(xe[Be]=1,ye.push(Be)):Ve.push(Be)}Ro.measurePerformance&&(console.log(`[Mask Building] Time: ${(performance.now()-M).toFixed(2)}ms`),console.log(`  Shape pixels: ${me} / ${v*f} (${(me/(v*f)*100).toFixed(1)}%)`),console.log(`  Interior pixels: ${Ve.length}`),console.log(`  Boundary pixels: ${ye.length}`));let St=I2(k,xe,new Uint32Array(Ve),new Uint32Array(ye),v,f),$t=performance.now(),Ze=j2(St,k,xe,v,f);Ro.measurePerformance&&console.log(`[Poisson Solve] Time: ${(performance.now()-$t).toFixed(2)}ms`);let Pe=0,Wa;for(let Z=0;Z<Ve.length;Z++){let pe=Ve[Z];Ze[pe]>Pe&&(Pe=Ze[pe])}let Da=document.createElement("canvas");Da.width=v,Da.height=f;let rl=Da.getContext("2d"),G=rl.createImageData(v,f);for(let Z=0;Z<f;Z++)for(let pe=0;pe<v;pe++){let Be=Z*v+pe,zt=Be*4;if(!k[Be])G.data[zt]=255,G.data[zt+1]=255,G.data[zt+2]=255,G.data[zt+3]=0;else{let Bs=255*(1-Ze[Be]/Pe);G.data[zt]=Bs,G.data[zt+1]=Bs,G.data[zt+2]=Bs,G.data[zt+3]=255}}rl.putImageData(G,0,0),a.imageSmoothingEnabled=!0,a.imageSmoothingQuality="high",a.drawImage(Da,0,0,v,f,0,0,p,c);let q=a.getImageData(0,0,p,c),de=Math.ceil(p*m),ot=Math.ceil(c*m),Tr=document.createElement("canvas");Tr.width=p,Tr.height=c;let nl=Tr.getContext("2d");nl.drawImage(n,de,ot,p-2*de,c-2*ot);let g2=nl.getImageData(0,0,p,c);for(let Z=0;Z<q.data.length;Z+=4){let pe=g2.data[Z+3],Be=q.data[Z+3];pe===0?(q.data[Z]=255,q.data[Z+1]=0):(q.data[Z]=Be===0?0:q.data[Z],q.data[Z+1]=pe),q.data[Z+2]=255,q.data[Z+3]=255}a.putImageData(q,0,0),Wa=q,t.toBlob(Z=>{if(!Z){i(new Error("Failed to create PNG blob"));return}if(Ro.measurePerformance){let pe=performance.now()-s;if(console.log(`[Total Processing Time] ${pe.toFixed(2)}ms`),x<1){let Be=pe*Math.pow(p*c/(v*f),1.5);console.log(`[Estimated time at full resolution] ~${Be.toFixed(0)}ms`),console.log(`[Time saved] ~${(Be-pe).toFixed(0)}ms (${Math.round(Be/pe)}\xD7 faster)`)}}l({imageData:Wa,pngBlob:Z})},"image/png")},n.onerror=()=>i(new Error("Failed to load image")),n.src=typeof e=="string"?e:URL.createObjectURL(e)})}function I2(e,t,a,o,l,i){let r=a.length,n=new Int32Array(r*4);for(let s=0;s<r;s++){let u=a[s],d=u%l,p=Math.floor(u/l);n[s*4+0]=d<l-1&&e[u+1]?u+1:-1,n[s*4+1]=d>0&&e[u-1]?u-1:-1,n[s*4+2]=p>0&&e[u-l]?u-l:-1,n[s*4+3]=p<i-1&&e[u+l]?u+l:-1}return{interiorPixels:a,boundaryPixels:o,pixelCount:r,neighborIndices:n}}function j2(e,t,a,o,l){let i=Ro.iterations,r=.01,n=new Float32Array(o*l),{interiorPixels:s,neighborIndices:u,pixelCount:d}=e,p=performance.now(),c=1.9,h=[],y=[];for(let v=0;v<d;v++){let f=s[v],m=f%o,g=Math.floor(f/o);(m+g)%2===0?h.push(v):y.push(v)}for(let v=0;v<i;v++){for(let f of h){let m=s[f],g=u[f*4+0],_=u[f*4+1],S=u[f*4+2],C=u[f*4+3],b=0;g>=0&&(b+=n[g]),_>=0&&(b+=n[_]),S>=0&&(b+=n[S]),C>=0&&(b+=n[C]);let z=(r+b)/4;n[m]=c*z+(1-c)*n[m]}for(let f of y){let m=s[f],g=u[f*4+0],_=u[f*4+1],S=u[f*4+2],C=u[f*4+3],b=0;g>=0&&(b+=n[g]),_>=0&&(b+=n[_]),S>=0&&(b+=n[S]),C>=0&&(b+=n[C]);let z=(r+b)/4;n[m]=c*z+(1-c)*n[m]}}let x=new Float32Array(o*l);for(let v=0;v<3;v++){x.set(n);for(let f=0;f<d;f++){let m=s[f],g=u[f*4+0],_=u[f*4+1],S=u[f*4+2],C=u[f*4+3],b=0,z=0;g>=0&&(b+=x[g],z++),_>=0&&(b+=x[_],z++),S>=0&&(b+=x[S],z++),C>=0&&(b+=x[C],z++),n[m]=z>0?(x[m]+b/z)*.5:x[m]}}if(Ro.measurePerformance){let v=performance.now()-p;console.log(`[Optimized Poisson Solver (SOR \u03C9=${c})]`),console.log(`  Working size: ${o}\xD7${l}`),console.log(`  Iterations: ${i}`),console.log(`  Time: ${v.toFixed(2)}ms`),console.log(`  Interior pixels processed: ${d}`),console.log(`  Speed: ${(i*d/(v*1e3)).toFixed(2)} Mpixels/sec`)}return n}var wu={none:0,circle:1,daisy:2,diamond:3,metaballs:4};function B(e){if(Array.isArray(e))return e.length===4?e:e.length===3?[...e,1]:hl;if(typeof e!="string")return hl;let t,a,o,l=1;if(e.startsWith("#"))[t,a,o,l]=K2(e);else if(e.startsWith("rgb")){let i=Z2(e);if(i===null)return hl;[t,a,o,l]=i}else if(e.startsWith("hsl")){let i=P2(e);if(i===null)return hl;[t,a,o,l]=W2(i)}else return console.error("Unsupported color format",e),hl;return[Yr(t,0,1),Yr(a,0,1),Yr(o,0,1),Yr(l,0,1)]}function K2(e){if(e=e.replace(/^#/,""),(e.length===3||e.length===4)&&(e=e.split("").map(i=>i+i).join("")),e.length===6&&(e=e+"ff"),!/^[0-9a-f]{8}$/i.test(e))return console.warn("Invalid hex color"),hl;let t=parseInt(e.slice(0,2),16)/255,a=parseInt(e.slice(2,4),16)/255,o=parseInt(e.slice(4,6),16)/255,l=parseInt(e.slice(6,8),16)/255;return[t,a,o,l]}function Z2(e){let t=e.match(/^rgba?\s*\(\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)\s*(?:,\s*([0-9.]+))?\s*\)$/i);return t?[parseInt(t[1]??"0")/255,parseInt(t[2]??"0")/255,parseInt(t[3]??"0")/255,t[4]===void 0?1:parseFloat(t[4])]:null}function P2(e){let t=e.match(/^hsla?\s*\(\s*(\d+)\s*,\s*(\d+)%\s*,\s*(\d+)%\s*(?:,\s*([0-9.]+))?\s*\)$/i);return t?[parseInt(t[1]??"0"),parseInt(t[2]??"0"),parseInt(t[3]??"0"),t[4]===void 0?1:parseFloat(t[4])]:null}function W2(e){let[t,a,o,l]=e,i=t/360,r=a/100,n=o/100,s,u,d;if(a===0)s=u=d=n;else{let p=(y,x,v)=>(v<0&&(v+=1),v>1&&(v-=1),v<.16666666666666666?y+(x-y)*6*v:v<.5?x:v<.6666666666666666?y+(x-y)*(.6666666666666666-v)*6:y),c=n<.5?n*(1+r):n+r-n*r,h=2*n-c;s=p(h,c,i+1/3),u=p(h,c,i),d=p(h,c,i-1/3)}return[s,u,d,l]}var Yr=(e,t,a)=>Math.min(Math.max(e,t),a),hl=[.5,.5,.5,1];function Ne(){if(typeof window>"u")return;let e=new Image;return e.src=J2,e}var J2="data:image/png;base64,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";var Bu="data:image/gif;base64,R0lGODlhAQABAAAAACH5BAEKAAEALAAAAAABAAEAAAICTAEAOw==";var vl=E(I(),1);function Lm(e){let t=vl.useRef(void 0),a=vl.useCallback(o=>{let l=e.map(i=>{if(i!=null){if(typeof i=="function"){let r=i,n=r(o);return typeof n=="function"?n:()=>{r(null)}}return i.current=o,()=>{i.current=null}}});return()=>{l.forEach(i=>i?.())}},e);return vl.useMemo(()=>e.every(o=>o==null)?null:o=>{t.current&&(t.current(),t.current=void 0),o!=null&&(t.current=a(o))},e)}function zu(e){if(e.naturalWidth<1024&&e.naturalHeight<1024){if(e.naturalWidth<1||e.naturalHeight<1)return;let t=e.naturalWidth/e.naturalHeight;e.width=Math.round(t>1?1024*t:1024),e.height=Math.round(t>1?1024:1024/t)}}var Pm=E(W(),1);async function Zm(e){let t={},a=[],o=i=>{try{return i.startsWith("/")||new URL(i),!0}catch{return!1}},l=i=>{try{return i.startsWith("/")?!1:new URL(i,window.location.origin).origin!==window.location.origin}catch{return!1}};return Object.entries(e).forEach(([i,r])=>{if(typeof r=="string"){let n=r||Bu;if(!o(n)){console.warn(`Uniform "${i}" has invalid URL "${n}". Skipping image loading.`);return}let s=new Promise((u,d)=>{let p=new Image;l(n)&&(p.crossOrigin="anonymous"),p.onload=()=>{zu(p),t[i]=p,u()},p.onerror=()=>{console.error(`Could not set uniforms. Failed to load image at ${n}`),d()},p.src=n});a.push(s)}else if(r instanceof HTMLImageElement){let n=r.decode().then(()=>{zu(r),t[i]=r});a.push(n)}else t[i]=r}),await Promise.all(a),t}var U=(0,Ot.forwardRef)(function({fragmentShader:t,uniforms:a,webGlContextAttributes:o,speed:l=0,frame:i=0,width:r,height:n,minPixelRatio:s,maxPixelCount:u,mipmaps:d,style:p,...c},h){let[y,x]=(0,Ot.useState)(!1),v=(0,Ot.useRef)(null),f=(0,Ot.useRef)(null),m=(0,Ot.useRef)(o);(0,Ot.useEffect)(()=>((async()=>{let S=await Zm(a);v.current&&!f.current&&(f.current=new vi(v.current,t,S,m.current,l,i,s,u,d),x(!0))})(),()=>{f.current?.dispose(),f.current=null}),[t]),(0,Ot.useEffect)(()=>{let _=!1;return(async()=>{let C=await Zm(a);_||f.current?.setUniforms(C)})(),()=>{_=!0}},[a,y]),(0,Ot.useEffect)(()=>{f.current?.setSpeed(l)},[l,y]),(0,Ot.useEffect)(()=>{f.current?.setMaxPixelCount(u)},[u,y]),(0,Ot.useEffect)(()=>{f.current?.setMinPixelRatio(s)},[s,y]),(0,Ot.useEffect)(()=>{f.current?.setFrame(i)},[i,y]);let g=Lm([v,h]);return(0,Pm.jsx)("div",{ref:g,style:r!==void 0||n!==void 0?{width:typeof r=="string"&&isNaN(+r)===!1?+r:r,height:typeof n=="string"&&isNaN(+n)===!1?+n:n,...p}:p,...c})});U.displayName="ShaderMount";var Wm=E(I(),1);function V(e,t){if(Object.keys(e).length!==Object.keys(t).length)return!1;for(let a in e){if(a==="colors"){let o=Array.isArray(e.colors),l=Array.isArray(t.colors);if(!o||!l){if(Object.is(e.colors,t.colors)===!1)return!1;continue}if(e.colors?.length!==t.colors?.length||!e.colors?.every((i,r)=>i===t.colors?.[r]))return!1;continue}if(Object.is(e[a],t[a])===!1)return!1}return!0}var Jm=E(W(),1),ct={name:"Default",params:{...w,speed:1,frame:0,colors:["#e0eaff","#241d9a","#f75092","#9f50d3"],distortion:.8,swirl:.1,grainMixer:0,grainOverlay:0}},t_={name:"Purple",params:{...w,speed:.6,frame:0,colors:["#aaa7d7","#3c2b8e"],distortion:1,swirl:1,grainMixer:0,grainOverlay:0}},a_={name:"Beach",params:{...w,speed:.1,frame:0,colors:["#bcecf6","#00aaff","#00f7ff","#ffd447"],distortion:.8,swirl:.35,grainMixer:0,grainOverlay:0}},o_={name:"Ink",params:{...w,speed:1,frame:0,colors:["#ffffff","#000000"],distortion:1,swirl:.2,rotation:90,grainMixer:0,grainOverlay:0}},$m=[ct,o_,t_,a_],ed=(0,Wm.memo)(function({speed:t=ct.params.speed,frame:a=ct.params.frame,colors:o=ct.params.colors,distortion:l=ct.params.distortion,swirl:i=ct.params.swirl,grainMixer:r=ct.params.grainMixer,grainOverlay:n=ct.params.grainOverlay,fit:s=ct.params.fit,rotation:u=ct.params.rotation,scale:d=ct.params.scale,originX:p=ct.params.originX,originY:c=ct.params.originY,offsetX:h=ct.params.offsetX,offsetY:y=ct.params.offsetY,worldWidth:x=ct.params.worldWidth,worldHeight:v=ct.params.worldHeight,...f}){let m={u_colors:o.map(B),u_colorsCount:o.length,u_distortion:l,u_swirl:i,u_grainMixer:r,u_grainOverlay:n,u_fit:T[s],u_rotation:u,u_scale:d,u_offsetX:h,u_offsetY:y,u_originX:p,u_originY:c,u_worldWidth:x,u_worldHeight:v};return(0,Jm.jsx)(U,{...f,speed:t,frame:a,fragmentShader:Ns,uniforms:m})},V);var td=E(I(),1);var ad=E(W(),1),We={name:"Default",params:{...w,speed:.5,frame:0,colorBack:"#000000",colors:["#ffffff"],noiseScale:3,noiseIterations:8,radius:.25,thickness:.65,innerShape:.7,scale:.8}},l_={name:"Solar",params:{...w,speed:1,frame:0,colorBack:"#000000",colors:["#ffffff","#ffca0a","#fc6203","#fc620366"],noiseScale:2,noiseIterations:3,radius:.4,thickness:.8,innerShape:2,scale:2,offsetY:1}},i_={name:"Line",params:{...w,frame:0,colorBack:"#000000",colors:["#4540a4","#1fe8ff"],noiseScale:1.1,noiseIterations:2,radius:.38,thickness:.01,innerShape:.88,speed:4}},r_={name:"Cloud",params:{...w,frame:0,colorBack:"#81ADEC",colors:["#ffffff"],noiseScale:3,noiseIterations:8,radius:.5,thickness:.65,innerShape:.85,speed:.5,scale:2.5}},od=[We,i_,l_,r_],ld=(0,td.memo)(function({speed:t=We.params.speed,frame:a=We.params.frame,colorBack:o=We.params.colorBack,colors:l=We.params.colors,noiseScale:i=We.params.noiseScale,thickness:r=We.params.thickness,radius:n=We.params.radius,innerShape:s=We.params.innerShape,noiseIterations:u=We.params.noiseIterations,fit:d=We.params.fit,scale:p=We.params.scale,rotation:c=We.params.rotation,originX:h=We.params.originX,originY:y=We.params.originY,offsetX:x=We.params.offsetX,offsetY:v=We.params.offsetY,worldWidth:f=We.params.worldWidth,worldHeight:m=We.params.worldHeight,...g}){let _={u_colorBack:B(o),u_colors:l.map(B),u_colorsCount:l.length,u_noiseScale:i,u_thickness:r,u_radius:n,u_innerShape:s,u_noiseIterations:u,u_noiseTexture:Ne(),u_fit:T[d],u_scale:p,u_rotation:c,u_offsetX:x,u_offsetY:v,u_originX:h,u_originY:y,u_worldWidth:f,u_worldHeight:m};return(0,ad.jsx)(U,{...g,speed:t,frame:a,fragmentShader:Ys,uniforms:_})},V);var id=E(I(),1);var rd=E(W(),1),mt={name:"Default",params:{...D,speed:1,frame:0,colorFront:"#ffffff",colorMid:"#47a6ff",colorBack:"#000000",brightness:.05,contrast:.3}},n_={name:"Sensation",params:{...D,speed:1,frame:0,colorFront:"#00c8ff",colorMid:"#fbff00",colorBack:"#8b42ff",brightness:.19,contrast:.12,scale:3}},s_={name:"Bloodstream",params:{...D,speed:1,frame:0,colorFront:"#ff0000",colorMid:"#ff0000",colorBack:"#ffffff",brightness:.24,contrast:.17,scale:.7}},u_={name:"Ghost",params:{...D,speed:1,frame:0,colorFront:"#ffffff",colorMid:"#000000",colorBack:"#ffffff",brightness:0,contrast:1,scale:.55}},nd=[mt,n_,s_,u_],sd=(0,id.memo)(function({speed:t=mt.params.speed,frame:a=mt.params.frame,colorFront:o=mt.params.colorFront,colorMid:l=mt.params.colorMid,colorBack:i=mt.params.colorBack,brightness:r=mt.params.brightness,contrast:n=mt.params.contrast,fit:s=mt.params.fit,scale:u=mt.params.scale,rotation:d=mt.params.rotation,originX:p=mt.params.originX,originY:c=mt.params.originY,offsetX:h=mt.params.offsetX,offsetY:y=mt.params.offsetY,worldWidth:x=mt.params.worldWidth,worldHeight:v=mt.params.worldHeight,...f}){let m={u_colorFront:B(o),u_colorMid:B(l),u_colorBack:B(i),u_brightness:r,u_contrast:n,u_fit:T[s],u_scale:u,u_rotation:d,u_offsetX:h,u_offsetY:y,u_originX:p,u_originY:c,u_worldWidth:x,u_worldHeight:v};return(0,rd.jsx)(U,{...f,speed:t,frame:a,fragmentShader:Gs,uniforms:m})},V);var ud=E(I(),1);var fd=E(W(),1),lt={name:"Default",params:{...D,speed:1.5,frame:0,colorBack:"#000000",colors:["#ffc96b","#ff6200","#ff2f00","#421100","#1a0000"],size:1,sizeRange:0,spreading:1,stepsPerColor:4}},f_={name:"Shine",params:{...D,speed:.1,frame:0,colors:["#ffffff","#006aff","#fff675"],colorBack:"#000000",stepsPerColor:4,size:.3,sizeRange:.2,spreading:1,scale:.4}},c_={name:"Bubbles",params:{...D,speed:.4,frame:0,colors:["#D0D2D5"],colorBack:"#989CA4",stepsPerColor:2,size:.9,sizeRange:.7,spreading:1,scale:1.64}},m_={name:"Hallucinatory",params:{...D,speed:5,frame:0,colors:["#000000"],colorBack:"#ffe500",stepsPerColor:2,size:.65,sizeRange:0,spreading:.3,scale:.5}},cd=[lt,c_,f_,m_],md=(0,ud.memo)(function({speed:t=lt.params.speed,frame:a=lt.params.frame,colorBack:o=lt.params.colorBack,colors:l=lt.params.colors,size:i=lt.params.size,sizeRange:r=lt.params.sizeRange,spreading:n=lt.params.spreading,stepsPerColor:s=lt.params.stepsPerColor,fit:u=lt.params.fit,scale:d=lt.params.scale,rotation:p=lt.params.rotation,originX:c=lt.params.originX,originY:h=lt.params.originY,offsetX:y=lt.params.offsetX,offsetY:x=lt.params.offsetY,worldWidth:v=lt.params.worldWidth,worldHeight:f=lt.params.worldHeight,...m}){let g={u_colorBack:B(o),u_colors:l.map(B),u_colorsCount:l.length,u_size:i,u_sizeRange:r,u_spreading:n,u_stepsPerColor:s,u_noiseTexture:Ne(),u_fit:T[u],u_scale:d,u_rotation:p,u_offsetX:y,u_offsetY:x,u_originX:c,u_originY:h,u_worldWidth:v,u_worldHeight:f};return(0,fd.jsx)(U,{...m,speed:t,frame:a,fragmentShader:Hs,uniforms:g})},V);var dd=E(I(),1);var pd=E(W(),1),Qe={name:"Default",params:{...D,colorBack:"#000000",colorFill:"#ffffff",colorStroke:"#ffaa00",size:2,gapX:32,gapY:32,strokeWidth:0,sizeRange:0,opacityRange:0,shape:"circle"}},d_={name:"Triangles",params:{...D,colorBack:"#ffffff",colorFill:"#ffffff",colorStroke:"#808080",size:5,gapX:32,gapY:32,strokeWidth:1,sizeRange:0,opacityRange:0,shape:"triangle"}},p_={name:"Tree line",params:{...D,colorBack:"#f4fce7",colorFill:"#052e19",colorStroke:"#000000",size:8,gapX:20,gapY:90,strokeWidth:0,sizeRange:1,opacityRange:.6,shape:"circle"}},g_={name:"Wallpaper",params:{...D,colorBack:"#204030",colorFill:"#000000",colorStroke:"#bd955b",size:9,gapX:32,gapY:32,strokeWidth:1,sizeRange:0,opacityRange:0,shape:"diamond"}},gd=[Qe,d_,p_,g_],hd=(0,dd.memo)(function({colorBack:t=Qe.params.colorBack,colorFill:a=Qe.params.colorFill,colorStroke:o=Qe.params.colorStroke,size:l=Qe.params.size,gapX:i=Qe.params.gapX,gapY:r=Qe.params.gapY,strokeWidth:n=Qe.params.strokeWidth,sizeRange:s=Qe.params.sizeRange,opacityRange:u=Qe.params.opacityRange,shape:d=Qe.params.shape,fit:p=Qe.params.fit,scale:c=Qe.params.scale,rotation:h=Qe.params.rotation,originX:y=Qe.params.originX,originY:x=Qe.params.originY,offsetX:v=Qe.params.offsetX,offsetY:f=Qe.params.offsetY,worldWidth:m=Qe.params.worldWidth,worldHeight:g=Qe.params.worldHeight,maxPixelCount:_=6016*3384,...S}){let C={u_colorBack:B(t),u_colorFill:B(a),u_colorStroke:B(o),u_dotSize:l,u_gapX:i,u_gapY:r,u_strokeWidth:n,u_sizeRange:s,u_opacityRange:u,u_shape:ks[d],u_fit:T[p],u_scale:c,u_rotation:h,u_offsetX:v,u_offsetY:f,u_originX:y,u_originY:x,u_worldWidth:m,u_worldHeight:g};return(0,pd.jsx)(U,{...S,maxPixelCount:_,fragmentShader:Fs,uniforms:C})},V);var vd=E(I(),1);var _d=E(W(),1),Et={name:"Default",params:{...D,scale:.6,speed:.5,frame:0,colors:["#4449CF","#FFD1E0","#F94446","#FFD36B","#FFFFFF"],stepsPerColor:2,softness:0}},h_={name:"Bubblegum",params:{...D,speed:2,frame:0,colors:["#ffffff","#ff9e9e","#5f57ff","#00f7ff"],stepsPerColor:1,softness:.5,scale:1.6}},v_={name:"Spots",params:{...D,speed:.6,frame:0,colors:["#ff7b00","#f9ffeb","#320d82"],stepsPerColor:1,softness:0,scale:1}},__={name:"First contact",params:{...D,speed:2,frame:0,colors:["#e8cce6","#120d22","#442c44","#e6baba","#fff5f5"],stepsPerColor:2,softness:0,scale:.2}},xd=[Et,v_,__,h_],yd=(0,vd.memo)(function({speed:t=Et.params.speed,frame:a=Et.params.frame,colors:o=Et.params.colors,stepsPerColor:l=Et.params.stepsPerColor,softness:i=Et.params.softness,fit:r=Et.params.fit,scale:n=Et.params.scale,rotation:s=Et.params.rotation,originX:u=Et.params.originX,originY:d=Et.params.originY,offsetX:p=Et.params.offsetX,offsetY:c=Et.params.offsetY,worldWidth:h=Et.params.worldWidth,worldHeight:y=Et.params.worldHeight,...x}){let v={u_colors:o.map(B),u_colorsCount:o.length,u_stepsPerColor:l,u_softness:i,u_fit:T[r],u_scale:n,u_rotation:s,u_offsetX:p,u_offsetY:c,u_originX:u,u_originY:d,u_worldWidth:h,u_worldHeight:y};return(0,_d.jsx)(U,{...x,speed:t,frame:a,fragmentShader:Qs,uniforms:v})},V);var Sd=E(I(),1);var bd=E(W(),1),At={name:"Default",params:{...w,scale:1,speed:1,frame:0,colorBack:"#000000",colors:["#6e33cc","#ff5500","#ffc105","#ffc800","#f585ff"],count:10,size:.83}},x_={name:"Ink Drops",params:{...w,scale:1,speed:2,frame:0,colorBack:"#ffffff00",colors:["#000000"],count:18,size:.1}},y_={name:"Background",params:{...w,speed:.5,frame:0,colors:["#ae00ff","#00ff95","#ffc105"],colorBack:"#2a273f",count:13,size:.81,scale:4,rotation:0,offsetX:-.3}},S_={name:"Solar",params:{...w,speed:1,frame:0,colors:["#ffc800","#ff5500","#ffc105"],colorBack:"#102f84",count:7,size:.75,scale:1}},Ad=[At,x_,S_,y_],Cd=(0,Sd.memo)(function({speed:t=At.params.speed,frame:a=At.params.frame,colorBack:o=At.params.colorBack,colors:l=At.params.colors,size:i=At.params.size,count:r=At.params.count,fit:n=At.params.fit,rotation:s=At.params.rotation,scale:u=At.params.scale,originX:d=At.params.originX,originY:p=At.params.originY,offsetX:c=At.params.offsetX,offsetY:h=At.params.offsetY,worldWidth:y=At.params.worldWidth,worldHeight:x=At.params.worldHeight,...v}){let f={u_colorBack:B(o),u_colors:l.map(B),u_colorsCount:l.length,u_size:i,u_count:r,u_noiseTexture:Ne(),u_fit:T[n],u_rotation:s,u_scale:u,u_offsetX:c,u_offsetY:h,u_originX:d,u_originY:p,u_worldWidth:y,u_worldHeight:x};return(0,bd.jsx)(U,{...v,speed:t,frame:a,fragmentShader:qs,uniforms:f})},V);var wd=E(I(),1);var Bd=E(W(),1),it={name:"Default",params:{...D,scale:.6,colorFront:"#ffbb00",colorBack:"#000000",shape:0,frequency:.5,amplitude:.5,spacing:1.2,proportion:.1,softness:0}},b_={name:"Groovy",params:{...D,scale:5,rotation:90,colorFront:"#fcfcee",colorBack:"#ff896b",shape:3,frequency:.2,amplitude:.25,spacing:1.17,proportion:.57,softness:0}},A_={name:"Tangled up",params:{...D,scale:.5,rotation:0,colorFront:"#133a41",colorBack:"#c2d8b6",shape:2.07,frequency:.44,amplitude:.57,spacing:1.05,proportion:.75,softness:0}},C_={name:"Ride the wave",params:{...D,scale:1.7,rotation:0,colorFront:"#fdffe6",colorBack:"#1f1f1f",shape:2.25,frequency:.2,amplitude:1,spacing:1.25,proportion:1,softness:0}},zd=[it,b_,A_,C_],Od=(0,wd.memo)(function({colorFront:t=it.params.colorFront,colorBack:a=it.params.colorBack,shape:o=it.params.shape,frequency:l=it.params.frequency,amplitude:i=it.params.amplitude,spacing:r=it.params.spacing,proportion:n=it.params.proportion,softness:s=it.params.softness,fit:u=it.params.fit,scale:d=it.params.scale,rotation:p=it.params.rotation,offsetX:c=it.params.offsetX,offsetY:h=it.params.offsetY,originX:y=it.params.originX,originY:x=it.params.originY,worldWidth:v=it.params.worldWidth,worldHeight:f=it.params.worldHeight,maxPixelCount:m=6016*3384,...g}){let _={u_colorFront:B(t),u_colorBack:B(a),u_shape:o,u_frequency:l,u_amplitude:i,u_spacing:r,u_proportion:n,u_softness:s,u_fit:T[u],u_scale:d,u_rotation:p,u_offsetX:c,u_offsetY:h,u_originX:y,u_originY:x,u_worldWidth:v,u_worldHeight:f};return(0,Bd.jsx)(U,{...g,fragmentShader:Is,uniforms:_})},V);var Ed=E(I(),1);var Ud=E(W(),1),Ue={name:"Default",params:{...D,speed:.5,frame:0,colorBack:"#632ad5",colorFront:"#fccff7",proportion:.35,softness:.1,octaveCount:1,persistence:1,lacunarity:1.5}},w_={name:"Nintendo Water",params:{...D,scale:1/.2,speed:.4,frame:0,colorBack:"#2d69d4",colorFront:"#d1eefc",proportion:.42,softness:0,octaveCount:2,persistence:.55,lacunarity:1.8}},B_={name:"Moss",params:{...D,scale:1/.15,speed:.02,frame:0,colorBack:"#05ff4a",colorFront:"#262626",proportion:.65,softness:.35,octaveCount:6,persistence:1,lacunarity:2.55}},z_={name:"Worms",params:{...D,scale:.9,speed:0,frame:0,colorBack:"#ffffff00",colorFront:"#595959",proportion:.5,softness:0,octaveCount:1,persistence:1,lacunarity:1.5}},Td=[Ue,w_,B_,z_],Md=(0,Ed.memo)(function({speed:t=Ue.params.speed,frame:a=Ue.params.frame,colorFront:o=Ue.params.colorFront,colorBack:l=Ue.params.colorBack,proportion:i=Ue.params.proportion,softness:r=Ue.params.softness,octaveCount:n=Ue.params.octaveCount,persistence:s=Ue.params.persistence,lacunarity:u,fit:d=Ue.params.fit,worldWidth:p=Ue.params.worldWidth,worldHeight:c=Ue.params.worldHeight,scale:h=Ue.params.scale,rotation:y=Ue.params.rotation,originX:x=Ue.params.originX,originY:v=Ue.params.originY,offsetX:f=Ue.params.offsetX,offsetY:m=Ue.params.offsetY,...g}){let _={u_colorBack:B(l),u_colorFront:B(o),u_proportion:i,u_softness:r??Ue.params.softness,u_octaveCount:n??Ue.params.octaveCount,u_persistence:s??Ue.params.persistence,u_lacunarity:u??Ue.params.lacunarity,u_fit:T[d],u_scale:h,u_rotation:y,u_offsetX:f,u_offsetY:m,u_originX:x,u_originY:v,u_worldWidth:p,u_worldHeight:c};return(0,Ud.jsx)(U,{...g,speed:t,frame:a,fragmentShader:Xs,uniforms:_})},V);var Dd=E(I(),1);var Rd=E(W(),1),Je={name:"Default",params:{...D,speed:.5,frame:0,colors:["#ff8247","#ffe53d"],stepsPerColor:3,colorGlow:"#ffffff",colorGap:"#2e0000",distortion:.4,gap:.04,glow:0,scale:.5}},O_={name:"Cells",params:{...D,scale:.5,speed:.5,frame:0,colors:["#ffffff"],stepsPerColor:1,colorGlow:"#ffffff",colorGap:"#000000",distortion:.5,gap:.03,glow:.8}},E_={name:"Bubbles",params:{...D,scale:.75,speed:.5,frame:0,colors:["#83c9fb"],stepsPerColor:1,colorGlow:"#ffffff",colorGap:"#ffffff",distortion:.4,gap:0,glow:1}},U_={name:"Lights",params:{...D,scale:3.3,speed:.5,frame:0,colors:["#fffffffc","#bbff00","#00ffff"],colorGlow:"#ff00d0",colorGap:"#ff00d0",stepsPerColor:2,distortion:.38,gap:0,glow:1}},Vd=[Je,U_,O_,E_],Nd=(0,Dd.memo)(function({speed:t=Je.params.speed,frame:a=Je.params.frame,colors:o=Je.params.colors,stepsPerColor:l=Je.params.stepsPerColor,colorGlow:i=Je.params.colorGlow,colorGap:r=Je.params.colorGap,distortion:n=Je.params.distortion,gap:s=Je.params.gap,glow:u=Je.params.glow,fit:d=Je.params.fit,scale:p=Je.params.scale,rotation:c=Je.params.rotation,originX:h=Je.params.originX,originY:y=Je.params.originY,offsetX:x=Je.params.offsetX,offsetY:v=Je.params.offsetY,worldWidth:f=Je.params.worldWidth,worldHeight:m=Je.params.worldHeight,...g}){let _={u_colors:o.map(B),u_colorsCount:o.length,u_stepsPerColor:l,u_colorGlow:B(i),u_colorGap:B(r),u_distortion:n,u_gap:s,u_glow:u,u_noiseTexture:Ne(),u_fit:T[d],u_scale:p,u_rotation:c,u_offsetX:x,u_offsetY:v,u_originX:h,u_originY:y,u_worldWidth:f,u_worldHeight:m};return(0,Rd.jsx)(U,{...g,speed:t,frame:a,fragmentShader:Ls,uniforms:_})},V);var Yd=E(I(),1);var Gd=E(W(),1),qe={name:"Default",params:{...D,rotation:0,speed:1,frame:0,colors:["#121212","#9470ff","#121212","#8838ff"],proportion:.45,softness:1,distortion:.25,swirl:.8,swirlIterations:10,shapeScale:.1,shape:"checks"}},T_={name:"Cauldron Pot",params:{...D,scale:.9,rotation:160,speed:10,frame:0,colors:["#a7e58b","#324472","#0a180d"],proportion:.64,softness:1,distortion:.2,swirl:.86,swirlIterations:7,shapeScale:.6,shape:"edge"}},M_={name:"Live Ink",params:{...D,scale:1.2,rotation:44,offsetY:-.3,speed:2.5,frame:0,colors:["#111314","#9faeab","#f3fee7","#f3fee7"],proportion:.05,softness:0,distortion:.25,swirl:.8,swirlIterations:10,shapeScale:.28,shape:"checks"}},D_={name:"Kelp",params:{...D,scale:.8,rotation:50,speed:20,frame:0,colors:["#dbff8f","#404f3e","#091316"],proportion:.67,softness:0,distortion:0,swirl:.2,swirlIterations:3,shapeScale:1,shape:"stripes"}},R_={name:"Nectar",params:{...D,scale:2,offsetY:.6,rotation:0,speed:4.2,frame:0,colors:["#151310","#d3a86b","#f0edea"],proportion:.24,softness:1,distortion:.21,swirl:.57,swirlIterations:10,shapeScale:.75,shape:"edge"}},V_={name:"Passion",params:{...D,scale:2.5,rotation:1.35,speed:3,frame:0,colors:["#3b1515","#954751","#ffc085"],proportion:.5,softness:1,distortion:.09,swirl:.9,swirlIterations:6,shapeScale:.25,shape:"checks"}},Hd=[qe,T_,M_,D_,R_,V_],Fd=(0,Yd.memo)(function({speed:t=qe.params.speed,frame:a=qe.params.frame,colors:o=qe.params.colors,proportion:l=qe.params.proportion,softness:i=qe.params.softness,distortion:r=qe.params.distortion,swirl:n=qe.params.swirl,swirlIterations:s=qe.params.swirlIterations,shapeScale:u=qe.params.shapeScale,shape:d=qe.params.shape,fit:p=qe.params.fit,scale:c=qe.params.scale,rotation:h=qe.params.rotation,originX:y=qe.params.originX,originY:x=qe.params.originY,offsetX:v=qe.params.offsetX,offsetY:f=qe.params.offsetY,worldWidth:m=qe.params.worldWidth,worldHeight:g=qe.params.worldHeight,..._}){let S={u_colors:o.map(B),u_colorsCount:o.length,u_proportion:l,u_softness:i,u_distortion:r,u_swirl:n,u_swirlIterations:s,u_shapeScale:u,u_shape:Ks[d],u_noiseTexture:Ne(),u_scale:c,u_rotation:h,u_fit:T[p],u_offsetX:v,u_offsetY:f,u_originX:y,u_originY:x,u_worldWidth:m,u_worldHeight:g};return(0,Gd.jsx)(U,{..._,speed:t,frame:a,fragmentShader:js,uniforms:S})},V);var kd=E(I(),1);var Qd=E(W(),1),Ye={name:"Default",params:{...w,offsetX:0,offsetY:-.55,colorBack:"#000000",colorBloom:"#0000ff",colors:["#a600ff6e","#6200fff0","#ffffff","#33fff5"],density:.3,spotty:.3,midIntensity:.4,midSize:.2,intensity:.8,bloom:.4,speed:.75,frame:0}},N_={name:"Warp",params:{...w,colorBack:"#000000",colorBloom:"#222288",colors:["#ff47d4","#ff8c00","#ffffff"],density:.45,spotty:.15,midIntensity:.4,midSize:.33,intensity:.79,bloom:.4,speed:2,frame:0}},Y_={name:"Linear",params:{...w,offsetX:.2,offsetY:-.8,colorBack:"#000000",colorBloom:"#eeeeee",colors:["#ffffff1f","#ffffff3d","#ffffff29"],density:.41,spotty:.25,midSize:.1,midIntensity:.75,intensity:.79,bloom:1,speed:.5,frame:0}},G_={name:"Ether",params:{...w,offsetX:-.6,colorBack:"#090f1d",colorBloom:"#ffffff",colors:["#148effa6","#c4dffebe","#232a47"],density:.03,spotty:.77,midSize:.1,midIntensity:.6,intensity:.6,bloom:.6,speed:1,frame:0}},qd=[Ye,N_,Y_,G_],Xd=(0,kd.memo)(function({speed:t=Ye.params.speed,frame:a=Ye.params.frame,colorBloom:o=Ye.params.colorBloom,colorBack:l=Ye.params.colorBack,colors:i=Ye.params.colors,density:r=Ye.params.density,spotty:n=Ye.params.spotty,midIntensity:s=Ye.params.midIntensity,midSize:u=Ye.params.midSize,intensity:d=Ye.params.intensity,bloom:p=Ye.params.bloom,fit:c=Ye.params.fit,scale:h=Ye.params.scale,rotation:y=Ye.params.rotation,originX:x=Ye.params.originX,originY:v=Ye.params.originY,offsetX:f=Ye.params.offsetX,offsetY:m=Ye.params.offsetY,worldWidth:g=Ye.params.worldWidth,worldHeight:_=Ye.params.worldHeight,...S}){let C={u_colorBloom:B(o),u_colorBack:B(l),u_colors:i.map(B),u_colorsCount:i.length,u_density:r,u_spotty:n,u_midIntensity:s,u_midSize:u,u_intensity:d,u_bloom:p,u_noiseTexture:Ne(),u_fit:T[c],u_scale:h,u_rotation:y,u_offsetX:f,u_offsetY:m,u_originX:x,u_originY:v,u_worldWidth:g,u_worldHeight:_};return(0,Qd.jsx)(U,{...S,speed:t,frame:a,fragmentShader:Zs,uniforms:C})},V);var Ld=E(I(),1);var Id=E(W(),1),Te={name:"Default",params:{...D,scale:1,colorBack:"#001429",colorFront:"#79D1FF",density:1,distortion:0,strokeWidth:.5,strokeTaper:0,strokeCap:0,noise:0,noiseFrequency:.3,softness:0,speed:1,frame:0}},H_={name:"Droplet",params:{...D,colorBack:"#bf40a0",colorFront:"#effafe",density:.9,distortion:0,strokeWidth:.28,strokeTaper:.18,strokeCap:1,noise:.74,noiseFrequency:.33,softness:.02,speed:1,frame:0}},F_={name:"Jungle",params:{...D,scale:1.3,density:.5,colorBack:"#a0ef2a",colorFront:"#288b18",distortion:0,strokeWidth:.5,strokeTaper:0,strokeCap:0,noise:1,noiseFrequency:.25,softness:0,speed:.75,frame:0}},k_={name:"Swirl",params:{...D,scale:.45,colorBack:"#b3e6d9",colorFront:"#1a2b4d",density:.2,distortion:0,strokeWidth:.5,strokeTaper:0,strokeCap:0,noise:0,noiseFrequency:.3,softness:.5,speed:1,frame:0}},jd=[Te,F_,H_,k_],Kd=(0,Ld.memo)(function({speed:t=Te.params.speed,frame:a=Te.params.frame,colorBack:o=Te.params.colorBack,colorFront:l=Te.params.colorFront,density:i=Te.params.density,distortion:r=Te.params.distortion,strokeWidth:n=Te.params.strokeWidth,strokeTaper:s=Te.params.strokeTaper,strokeCap:u=Te.params.strokeCap,noiseFrequency:d=Te.params.noiseFrequency,noise:p=Te.params.noise,softness:c=Te.params.softness,fit:h=Te.params.fit,rotation:y=Te.params.rotation,scale:x=Te.params.scale,originX:v=Te.params.originX,originY:f=Te.params.originY,offsetX:m=Te.params.offsetX,offsetY:g=Te.params.offsetY,worldWidth:_=Te.params.worldWidth,worldHeight:S=Te.params.worldHeight,...C}){let b={u_colorBack:B(o),u_colorFront:B(l),u_density:i,u_distortion:r,u_strokeWidth:n,u_strokeTaper:s,u_strokeCap:u,u_noiseFrequency:d,u_noise:p,u_softness:c,u_fit:T[h],u_scale:x,u_rotation:y,u_offsetX:m,u_offsetY:g,u_originX:v,u_originY:f,u_worldWidth:_,u_worldHeight:S};return(0,Id.jsx)(U,{...C,speed:t,frame:a,fragmentShader:Ps,uniforms:b})},V);var Zd=E(I(),1);var Pd=E(W(),1),Ge={name:"Default",params:{...w,speed:.32,frame:0,colorBack:"#330000",colors:["#ffd1d1","#ff8a8a","#660000"],bandCount:4,twist:.1,center:.2,proportion:.5,softness:0,noiseFrequency:.4,noise:.2}},Q_={name:"Opening",params:{...w,offsetX:-.4,offsetY:1,speed:.5,frame:0,colorBack:"#ff8b61",colors:["#fefff0","#ffd8bd","#ff8b61"],bandCount:2,twist:.3,center:.2,proportion:.5,softness:0,noiseFrequency:0,noise:0,scale:1}},q_={name:"007",params:{...w,speed:1,frame:0,colorBack:"#E9E7DA",colors:["#000000"],bandCount:5,twist:.3,center:0,proportion:0,softness:0,noiseFrequency:.5,noise:0}},X_={name:"Candy",params:{...w,speed:1,frame:0,colorBack:"#ffcd66",colors:["#6bbceb","#d7b3ff","#ff9fff"],bandCount:2,twist:.15,center:.2,proportion:.5,softness:1,noiseFrequency:.5,noise:0}},Wd=[Ge,q_,Q_,X_],Jd=(0,Zd.memo)(function({speed:t=Ge.params.speed,frame:a=Ge.params.frame,colorBack:o=Ge.params.colorBack,colors:l=Ge.params.colors,bandCount:i=Ge.params.bandCount,twist:r=Ge.params.twist,center:n=Ge.params.center,proportion:s=Ge.params.proportion,softness:u=Ge.params.softness,noiseFrequency:d=Ge.params.noiseFrequency,noise:p=Ge.params.noise,fit:c=Ge.params.fit,rotation:h=Ge.params.rotation,scale:y=Ge.params.scale,originX:x=Ge.params.originX,originY:v=Ge.params.originY,offsetX:f=Ge.params.offsetX,offsetY:m=Ge.params.offsetY,worldWidth:g=Ge.params.worldWidth,worldHeight:_=Ge.params.worldHeight,...S}){let C={u_colorBack:B(o),u_colors:l.map(B),u_colorsCount:l.length,u_bandCount:i,u_twist:r,u_center:n,u_proportion:s,u_softness:u,u_noiseFrequency:d,u_noise:p,u_fit:T[c],u_scale:y,u_rotation:h,u_offsetX:f,u_offsetY:m,u_originX:x,u_originY:v,u_worldWidth:g,u_worldHeight:_};return(0,Pd.jsx)(U,{...S,speed:t,frame:a,fragmentShader:Ws,uniforms:C})},V);var $d=E(I(),1);var ep=E(W(),1),dt={name:"Default",params:{...D,speed:1,frame:0,scale:.6,colorBack:"#000000",colorFront:"#00b2ff",shape:"sphere",type:"4x4",size:2}},L_={name:"Sine Wave",params:{...D,speed:1,frame:0,colorBack:"#730d54",colorFront:"#00becc",shape:"wave",type:"4x4",size:11,scale:1.2}},I_={name:"Bugs",params:{...D,speed:1,frame:0,colorBack:"#000000",colorFront:"#008000",shape:"dots",type:"random",size:9}},j_={name:"Ripple",params:{...w,speed:1,frame:0,colorBack:"#603520",colorFront:"#c67953",shape:"ripple",type:"2x2",size:3}},K_={name:"Swirl",params:{...w,speed:1,frame:0,colorBack:"#00000000",colorFront:"#47a8e1",shape:"swirl",type:"8x8",size:2}},Z_={name:"Warp",params:{...w,speed:1,frame:0,colorBack:"#301c2a",colorFront:"#56ae6c",shape:"warp",type:"4x4",size:2.5}},tp=[dt,Z_,L_,j_,I_,K_],ap=(0,$d.memo)(function({speed:t=dt.params.speed,frame:a=dt.params.frame,colorBack:o=dt.params.colorBack,colorFront:l=dt.params.colorFront,shape:i=dt.params.shape,type:r=dt.params.type,pxSize:n,size:s=n===void 0?dt.params.size:n,fit:u=dt.params.fit,scale:d=dt.params.scale,rotation:p=dt.params.rotation,originX:c=dt.params.originX,originY:h=dt.params.originY,offsetX:y=dt.params.offsetX,offsetY:x=dt.params.offsetY,worldWidth:v=dt.params.worldWidth,worldHeight:f=dt.params.worldHeight,...m}){let g={u_colorBack:B(o),u_colorFront:B(l),u_shape:$s[i],u_type:wi[r],u_pxSize:s,u_fit:T[u],u_scale:d,u_rotation:p,u_offsetX:y,u_offsetY:x,u_originX:c,u_originY:h,u_worldWidth:v,u_worldHeight:f};return(0,ep.jsx)(U,{...m,speed:t,frame:a,fragmentShader:Js,uniforms:g})});var op=E(I(),1);var lp=E(W(),1),rt={name:"Default",params:{...w,speed:1,frame:0,colorBack:"#000000",colors:["#7300ff","#eba8ff","#00bfff","#2a00ff"],softness:.5,intensity:.5,noise:.25,shape:"corners"}},P_={name:"Wave",params:{...D,speed:1,frame:0,colorBack:"#000a0f",colors:["#c4730b","#bdad5f","#d8ccc7"],softness:.7,intensity:.15,noise:.5,shape:"wave"}},W_={name:"Dots",params:{...D,scale:.6,speed:1,frame:0,colorBack:"#0a0000",colors:["#6f0000","#0080ff","#f2ebc9","#33cc33"],softness:1,intensity:1,noise:.7,shape:"dots"}},J_={name:"Truchet",params:{...D,speed:1,frame:0,colorBack:"#0a0000",colors:["#6f2200","#eabb7c","#39b523"],softness:0,intensity:.2,noise:1,shape:"truchet"}},$_={name:"Ripple",params:{...w,scale:.5,speed:1,frame:0,colorBack:"#140a00",colors:["#6f2d00","#88ddae","#2c0b1d"],softness:.5,intensity:.5,noise:.5,shape:"ripple"}},ex={name:"Blob",params:{...w,scale:1.3,speed:1,frame:0,colorBack:"#0f0e18",colors:["#3e6172","#a49b74","#568c50"],softness:0,intensity:.15,noise:.5,shape:"blob"}},ip=[rt,P_,W_,J_,$_,ex],rp=(0,op.memo)(function({speed:t=rt.params.speed,frame:a=rt.params.frame,colorBack:o=rt.params.colorBack,colors:l=rt.params.colors,softness:i=rt.params.softness,intensity:r=rt.params.intensity,noise:n=rt.params.noise,shape:s=rt.params.shape,fit:u=rt.params.fit,scale:d=rt.params.scale,rotation:p=rt.params.rotation,originX:c=rt.params.originX,originY:h=rt.params.originY,offsetX:y=rt.params.offsetX,offsetY:x=rt.params.offsetY,worldWidth:v=rt.params.worldWidth,worldHeight:f=rt.params.worldHeight,...m}){let g={u_colorBack:B(o),u_colors:l.map(B),u_colorsCount:l.length,u_softness:i,u_intensity:r,u_noise:n,u_shape:tu[s],u_noiseTexture:Ne(),u_fit:T[u],u_scale:d,u_rotation:p,u_offsetX:y,u_offsetY:x,u_originX:c,u_originY:h,u_worldWidth:v,u_worldHeight:f};return(0,lp.jsx)(U,{...m,speed:t,frame:a,fragmentShader:eu,uniforms:g})});var np=E(I(),1);var sp=E(W(),1),ie={name:"Default",params:{...w,speed:1,frame:0,scale:.6,colorBack:"#000000",colors:["#0dc1fd","#d915ef","#ff3f2ecc"],roundness:.25,thickness:.1,margin:0,marginLeft:0,marginRight:0,marginTop:0,marginBottom:0,aspectRatio:"auto",softness:.75,intensity:.2,bloom:.25,spots:4,spotSize:.5,pulse:.25,smoke:.3,smokeSize:.6}},tx={name:"Circle",params:{...w,aspectRatio:"square",scale:.6,speed:1,frame:0,colorBack:"#000000",colors:["#0dc1fd","#d915ef","#ff3f2ecc"],roundness:1,margin:0,marginLeft:0,marginRight:0,marginTop:0,marginBottom:0,thickness:0,softness:.75,intensity:.2,bloom:.45,spots:3,spotSize:.4,pulse:.5,smoke:1,smokeSize:0}},ax={name:"Northern lights",params:{...w,speed:.18,scale:1.1,frame:0,colors:["#4c4794","#774a7d","#12694a","#0aff78","#4733cc"],colorBack:"#0c182c",roundness:0,thickness:1,softness:1,margin:0,marginLeft:0,marginRight:0,marginTop:0,marginBottom:0,aspectRatio:"auto",intensity:.1,bloom:.2,spots:4,spotSize:.25,pulse:0,smoke:.32,smokeSize:.5}},ox={name:"Solid line",params:{...w,speed:1,frame:0,colors:["#81ADEC"],colorBack:"#00000000",roundness:0,thickness:.05,margin:0,marginLeft:0,marginRight:0,marginTop:0,marginBottom:0,aspectRatio:"auto",softness:0,intensity:0,bloom:.15,spots:4,spotSize:1,pulse:0,smoke:0,smokeSize:0}},up=[ie,tx,ax,ox],fp=(0,np.memo)(function({speed:t=ie.params.speed,frame:a=ie.params.frame,colors:o=ie.params.colors,colorBack:l=ie.params.colorBack,roundness:i=ie.params.roundness,thickness:r=ie.params.thickness,aspectRatio:n=ie.params.aspectRatio,softness:s=ie.params.softness,bloom:u=ie.params.bloom,intensity:d=ie.params.intensity,spots:p=ie.params.spots,spotSize:c=ie.params.spotSize,pulse:h=ie.params.pulse,smoke:y=ie.params.smoke,smokeSize:x=ie.params.smokeSize,margin:v,marginLeft:f=v??ie.params.marginLeft,marginRight:m=v??ie.params.marginRight,marginTop:g=v??ie.params.marginTop,marginBottom:_=v??ie.params.marginBottom,fit:S=ie.params.fit,rotation:C=ie.params.rotation,scale:b=ie.params.scale,originX:z=ie.params.originX,originY:M=ie.params.originY,offsetX:O=ie.params.offsetX,offsetY:Y=ie.params.offsetY,worldWidth:k=ie.params.worldWidth,worldHeight:xe=ie.params.worldHeight,...me}){let ye={u_colorBack:B(l),u_colors:o.map(B),u_colorsCount:o.length,u_roundness:i,u_thickness:r,u_marginLeft:f,u_marginRight:m,u_marginTop:g,u_marginBottom:_,u_aspectRatio:ou[n],u_softness:s,u_intensity:d,u_bloom:u,u_spots:p,u_spotSize:c,u_pulse:h,u_smoke:y,u_smokeSize:x,u_noiseTexture:Ne(),u_fit:T[S],u_rotation:C,u_scale:b,u_offsetX:O,u_offsetY:Y,u_originX:z,u_originY:M,u_worldWidth:k,u_worldHeight:xe};return(0,sp.jsx)(U,{...me,speed:t,frame:a,fragmentShader:au,uniforms:ye})},V);var cp=E(I(),1);var mp=E(W(),1),ze={name:"Default",params:{...w,speed:.5,frame:0,colors:["#ff9d00","#fd4f30","#809bff","#6d2eff","#333aff","#f15cff","#ffd557"],colorBack:"#000000",angle1:0,angle2:0,length:1.1,edges:!1,blur:0,fadeIn:1,fadeOut:.3,gradient:0,density:3,scale:.8}},lx={name:"Glass",params:{...w,rotation:112,speed:1,frame:0,colors:["#00cfff","#ff2d55","#34c759","#af52de"],colorBack:"#ffffff00",angle1:.3,angle2:.3,length:1,edges:!0,blur:.25,fadeIn:.85,fadeOut:.3,gradient:0,density:1.6}},ix={name:"Gradient",params:{...w,speed:.5,frame:0,colors:["#f2ff00","#00000000","#00000000","#5a0283","#005eff"],colorBack:"#8ffff2",angle1:.4,angle2:.4,length:3,edges:!1,blur:.5,fadeIn:1,fadeOut:.39,gradient:.78,density:1.65,scale:1.72,rotation:270,offsetX:.18}},rx={name:"Opening",params:{...w,speed:2,frame:0,colors:["#00ffff"],colorBack:"#570044",angle1:-1,angle2:-1,length:.52,edges:!1,blur:0,fadeIn:0,fadeOut:1,gradient:0,density:2.21,scale:2.32,rotation:360,offsetX:-.3,offsetY:.6}},dp=[ze,lx,ix,rx],pp=(0,cp.memo)(function({speed:t=ze.params.speed,frame:a=ze.params.frame,colors:o=ze.params.colors,colorBack:l=ze.params.colorBack,angle1:i=ze.params.angle1,angle2:r=ze.params.angle2,length:n=ze.params.length,edges:s=ze.params.edges,blur:u=ze.params.blur,fadeIn:d=ze.params.fadeIn,fadeOut:p=ze.params.fadeOut,density:c=ze.params.density,gradient:h=ze.params.gradient,fit:y=ze.params.fit,scale:x=ze.params.scale,rotation:v=ze.params.rotation,originX:f=ze.params.originX,originY:m=ze.params.originY,offsetX:g=ze.params.offsetX,offsetY:_=ze.params.offsetY,worldWidth:S=ze.params.worldWidth,worldHeight:C=ze.params.worldHeight,...b}){let z={u_colors:o.map(B),u_colorsCount:o.length,u_colorBack:B(l),u_angle1:i,u_angle2:r,u_length:n,u_edges:s,u_blur:u,u_fadeIn:d,u_fadeOut:p,u_density:c,u_gradient:h,u_fit:T[y],u_scale:x,u_rotation:v,u_offsetX:g,u_offsetY:_,u_originX:f,u_originY:m,u_worldWidth:S,u_worldHeight:C};return(0,mp.jsx)(U,{...b,speed:t,frame:a,fragmentShader:lu,uniforms:z})},V);var gp=E(I(),1);var hp=E(W(),1),He={name:"Default",params:{...w,rotation:270,speed:0,frame:0,colors:["#ffad0a","#6200ff","#e2a3ff","#ff99fd"],positions:2,waveX:1,waveXShift:.6,waveY:1,waveYShift:.21,mixing:.69,grainMixer:0,grainOverlay:0}},nx={name:"Sea",params:{...w,speed:0,frame:0,colors:["#013b65","#03738c","#a3d3ff","#f2faef"],positions:0,waveX:.53,waveXShift:0,waveY:.95,waveYShift:.64,mixing:.37,grainMixer:0,grainOverlay:0}},sx={name:"1960s",params:{...w,speed:0,frame:0,colors:["#000000","#082400","#b1aa91","#8e8c15"],positions:42,waveX:.45,waveXShift:0,waveY:1,waveYShift:0,mixing:.2,grainMixer:.37,grainOverlay:.78}},ux={name:"Sunset",params:{...w,speed:0,frame:0,colors:["#264653","#9c2b2b","#f4a261","#ffffff"],positions:0,waveX:.6,waveXShift:.7,waveY:.7,waveYShift:.7,mixing:.37,grainMixer:0,grainOverlay:0}},vp=[He,sx,ux,nx],_p=(0,gp.memo)(function({speed:t=He.params.speed,frame:a=He.params.frame,colors:o=He.params.colors,positions:l=He.params.positions,waveX:i=He.params.waveX,waveXShift:r=He.params.waveXShift,waveY:n=He.params.waveY,waveYShift:s=He.params.waveYShift,mixing:u=He.params.mixing,grainMixer:d=He.params.grainMixer,grainOverlay:p=He.params.grainOverlay,fit:c=He.params.fit,rotation:h=He.params.rotation,scale:y=He.params.scale,originX:x=He.params.originX,originY:v=He.params.originY,offsetX:f=He.params.offsetX,offsetY:m=He.params.offsetY,worldWidth:g=He.params.worldWidth,worldHeight:_=He.params.worldHeight,...S}){let C={u_colors:o.map(B),u_colorsCount:o.length,u_positions:l,u_waveX:i,u_waveXShift:r,u_waveY:n,u_waveYShift:s,u_mixing:u,u_grainMixer:d,u_grainOverlay:p,u_fit:T[c],u_rotation:h,u_scale:y,u_offsetX:f,u_offsetY:m,u_originX:x,u_originY:v,u_worldWidth:g,u_worldHeight:_};return(0,hp.jsx)(U,{...S,speed:t,frame:a,fragmentShader:iu,uniforms:C})},V);var xp=E(I(),1);var yp=E(W(),1),be={name:"Default",params:{...w,scale:1,speed:0,frame:0,colorBack:"#000000",colors:["#00bbff","#00ffe1","#ffffff"],radius:.8,focalDistance:.99,focalAngle:0,falloff:.24,mixing:.5,distortion:0,distortionShift:0,distortionFreq:12,grainMixer:0,grainOverlay:0}},fx={name:"Cross Section",params:{...w,scale:1,speed:0,frame:0,colorBack:"#3d348b",colors:["#7678ed","#f7b801","#f18701","#37a066"],radius:1,focalDistance:0,focalAngle:0,falloff:0,mixing:0,distortion:1,distortionShift:0,distortionFreq:12,grainMixer:0,grainOverlay:0}},cx={name:"Radial",params:{...w,scale:1,speed:0,frame:0,colorBack:"#264653",colors:["#9c2b2b","#f4a261","#ffffff"],radius:1,focalDistance:0,focalAngle:0,falloff:0,mixing:1,distortion:0,distortionShift:0,distortionFreq:12,grainMixer:0,grainOverlay:0}},mx={name:"Lo-Fi",params:{...w,speed:0,frame:0,colorBack:"#2e1f27",colors:["#d72638","#3f88c5","#f49d37"],radius:1,focalDistance:0,focalAngle:0,falloff:.9,mixing:.7,distortion:0,distortionShift:0,distortionFreq:12,grainMixer:1,grainOverlay:.5}},Sp=[be,mx,fx,cx],bp=(0,xp.memo)(function({speed:t=be.params.speed,frame:a=be.params.frame,colorBack:o=be.params.colorBack,colors:l=be.params.colors,radius:i=be.params.radius,focalDistance:r=be.params.focalDistance,focalAngle:n=be.params.focalAngle,falloff:s=be.params.falloff,grainMixer:u=be.params.grainMixer,mixing:d=be.params.mixing,distortion:p=be.params.distortion,distortionShift:c=be.params.distortionShift,distortionFreq:h=be.params.distortionFreq,grainOverlay:y=be.params.grainOverlay,fit:x=be.params.fit,rotation:v=be.params.rotation,scale:f=be.params.scale,originX:m=be.params.originX,originY:g=be.params.originY,offsetX:_=be.params.offsetX,offsetY:S=be.params.offsetY,worldWidth:C=be.params.worldWidth,worldHeight:b=be.params.worldHeight,...z}){let M={u_colorBack:B(o),u_colors:l.map(B),u_colorsCount:l.length,u_radius:i,u_focalDistance:r,u_focalAngle:n,u_falloff:s,u_mixing:d,u_distortion:p,u_distortionShift:c,u_distortionFreq:h,u_grainMixer:u,u_grainOverlay:y,u_fit:T[x],u_rotation:v,u_scale:f,u_offsetX:_,u_offsetY:S,u_originX:m,u_originY:g,u_worldWidth:C,u_worldHeight:b};return(0,yp.jsx)(U,{...z,speed:t,frame:a,fragmentShader:ru,uniforms:M})},V);var Ap=E(I(),1);var Cp=E(W(),1),K={name:"Default",params:{...w,fit:"contain",scale:.9,speed:0,frame:0,colorBack:"#d3d2ab",colorPaper:"#ffffff",colorShadow:"#cccccc",blending:1,distortion:.75,clip:!1,angle:300,seed:4,roughness:.4,roughnessSize:.5,roughnessRows:0,fiber:.4,fiberSize:.5,folds:.5,foldSizeX:1,foldSizeY:1,foldOffsetX:0,foldOffsetY:0,wrinkles:1,wrinkleSize:.65,crumples:0,crumpleCount:6,drops:.4}},dx={name:"Creased",params:{...w,fit:"contain",scale:.9,speed:0,frame:0,colorBack:"#d3d2ab",colorPaper:"#ffffff",colorShadow:"#b3b3b3",blending:1,distortion:-.5,clip:!1,angle:60,seed:49,roughness:.4,roughnessSize:.25,roughnessRows:0,fiber:.4,fiberSize:.5,folds:0,foldSizeX:.6,foldSizeY:.89,foldOffsetX:.59,foldOffsetY:1,wrinkles:0,wrinkleSize:.65,crumples:1,crumpleCount:4,drops:0}},px={name:"Spread",params:{...w,fit:"contain",scale:.9,speed:0,frame:0,colorBack:"#ffffff00",colorPaper:"#ffffffb5",colorShadow:"#b3b3b3",blending:1,distortion:-.3,clip:!0,angle:236,seed:613,roughness:.15,roughnessSize:.25,roughnessRows:0,fiber:.5,fiberSize:.5,folds:1,foldSizeX:.4,foldSizeY:.89,foldOffsetX:0,foldOffsetY:0,wrinkles:0,wrinkleSize:.65,crumples:0,crumpleCount:9,drops:0}},gx={name:"Flat",params:{...w,fit:"contain",scale:.9,speed:0,frame:0,colorBack:"#d4cdab",colorPaper:"#ffffffa8",colorShadow:"#b3b3b3",blending:1,distortion:0,clip:!1,angle:0,seed:455,roughness:1,roughnessSize:.5,roughnessRows:.6,fiber:.7,fiberSize:1,folds:0,foldSizeX:0,foldSizeY:.44,foldOffsetX:0,foldOffsetY:0,wrinkles:0,wrinkleSize:0,crumples:0,crumpleCount:6,drops:.2}},wp=[K,px,dx,gx],Bp=(0,Ap.memo)(function({speed:t=K.params.speed,frame:a=K.params.frame,image:o="",colorBack:l=K.params.colorBack,colorPaper:i=K.params.colorPaper,colorShadow:r=K.params.colorShadow,blending:n=K.params.blending,distortion:s=K.params.distortion,clip:u=K.params.clip,angle:d=K.params.angle,seed:p=K.params.seed,roughness:c=K.params.roughness,roughnessSize:h=K.params.roughnessSize,roughnessRows:y=K.params.roughnessRows,fiber:x=K.params.fiber,fiberScale:v,fiberSize:f=v===void 0?K.params.fiberSize:.2/v,folds:m=K.params.folds,foldSizeX:g=K.params.foldSizeX,foldSizeY:_=K.params.foldSizeY,foldOffsetX:S=K.params.foldOffsetX,foldOffsetY:C=K.params.foldOffsetY,wrinkles:b=K.params.wrinkles,wrinkleSize:z=K.params.wrinkleSize,crumples:M=K.params.crumples,foldsNumber:O,crumpleCount:Y=O===void 0?K.params.crumpleCount:O,drops:k=K.params.drops,fit:xe=K.params.fit,scale:me=K.params.scale,rotation:ye=K.params.rotation,originX:Ve=K.params.originX,originY:St=K.params.originY,offsetX:$t=K.params.offsetX,offsetY:Ze=K.params.offsetY,worldWidth:Pe=K.params.worldWidth,worldHeight:Wa=K.params.worldHeight,...Da}){let rl=typeof window<"u"&&{u_noiseTexture:Ne()},G={u_image:o,u_isImage:!!o,u_colorBack:B(l),u_colorPaper:B(i),u_colorShadow:B(r),u_blending:n,u_distortion:s,u_clip:u,u_angle:d,u_seed:p,u_roughness:c,u_roughnessSize:h,u_roughnessRows:y,u_fiber:x,u_fiberSize:f,u_folds:m,u_foldSizeX:g,u_foldSizeY:_,u_foldOffsetX:S,u_foldOffsetY:C,u_wrinkles:b,u_wrinkleSize:z,u_crumples:M,u_crumpleCount:Y,u_drops:k,...rl,u_fit:T[xe],u_scale:me,u_rotation:ye,u_offsetX:$t,u_offsetY:Ze,u_originX:Ve,u_originY:St,u_worldWidth:Pe,u_worldHeight:Wa};return(0,Cp.jsx)(U,{...Da,speed:t,frame:a,fragmentShader:nu,mipmaps:["u_image"],uniforms:G})},V);var zp=E(I(),1);var Op=E(W(),1),J={name:"Default",params:{...w,fit:"cover",speed:0,frame:0,colorBack:"#00000000",colorShadow:"#000000",colorHighlight:"#ffffff",shadows:.25,size:.5,angle:0,distortionShape:"prism",highlights:.1,shape:"lines",distortion:.5,shift:0,blur:0,edges:.25,stretch:0,margin:0,marginLeft:0,marginRight:0,marginTop:0,marginBottom:0,grainMixer:0,grainOverlay:0}},hx={name:"Waves",params:{...w,fit:"cover",scale:1.2,speed:0,frame:0,colorBack:"#00000000",colorShadow:"#000000",colorHighlight:"#ffffff",shadows:0,size:.9,angle:0,distortionShape:"contour",highlights:0,shape:"wave",distortion:.5,shift:0,blur:.1,edges:.5,stretch:1,margin:0,marginLeft:0,marginRight:0,marginTop:0,marginBottom:0,grainMixer:0,grainOverlay:.05}},vx={name:"Abstract",params:{...w,fit:"cover",scale:4,speed:0,frame:0,colorBack:"#00000000",colorShadow:"#000000",colorHighlight:"#ffffff",shadows:0,size:.7,angle:30,distortionShape:"flat",highlights:0,shape:"linesIrregular",distortion:1,shift:0,blur:1,edges:.5,stretch:1,margin:0,marginLeft:0,marginRight:0,marginTop:0,marginBottom:0,grainMixer:.1,grainOverlay:.1}},_x={name:"Folds",params:{...w,fit:"cover",speed:0,frame:0,colorBack:"#00000000",colorShadow:"#000000",colorHighlight:"#ffffff",shadows:.4,size:.4,angle:0,distortionShape:"cascade",highlights:0,shape:"lines",distortion:.75,shift:0,blur:.25,edges:.5,stretch:0,margin:.1,marginLeft:.1,marginRight:.1,marginTop:.1,marginBottom:.1,grainMixer:0,grainOverlay:0}},Ep=[J,vx,hx,_x],Up=(0,zp.memo)(function({speed:t=J.params.speed,frame:a=J.params.frame,colorBack:o=J.params.colorBack,colorShadow:l=J.params.colorShadow,colorHighlight:i=J.params.colorHighlight,image:r="",shadows:n=J.params.shadows,angle:s=J.params.angle,distortion:u=J.params.distortion,distortionShape:d=J.params.distortionShape,highlights:p=J.params.highlights,shape:c=J.params.shape,shift:h=J.params.shift,blur:y=J.params.blur,edges:x=J.params.edges,margin:v,marginLeft:f=v??J.params.marginLeft,marginRight:m=v??J.params.marginRight,marginTop:g=v??J.params.marginTop,marginBottom:_=v??J.params.marginBottom,grainMixer:S=J.params.grainMixer,grainOverlay:C=J.params.grainOverlay,stretch:b=J.params.stretch,count:z,size:M=z===void 0?J.params.size:Math.pow(1/(z*1.6),1/6)/.7-.5,fit:O=J.params.fit,scale:Y=J.params.scale,rotation:k=J.params.rotation,originX:xe=J.params.originX,originY:me=J.params.originY,offsetX:ye=J.params.offsetX,offsetY:Ve=J.params.offsetY,worldWidth:St=J.params.worldWidth,worldHeight:$t=J.params.worldHeight,...Ze}){let Pe={u_image:r,u_colorBack:B(o),u_colorShadow:B(l),u_colorHighlight:B(i),u_shadows:n,u_size:M,u_angle:s,u_distortion:u,u_shift:h,u_blur:y,u_edges:x,u_stretch:b,u_distortionShape:cu[d],u_highlights:p,u_shape:fu[c],u_marginLeft:f,u_marginRight:m,u_marginTop:g,u_marginBottom:_,u_grainMixer:S,u_grainOverlay:C,u_fit:T[O],u_scale:Y,u_rotation:k,u_offsetX:ye,u_offsetY:Ve,u_originX:xe,u_originY:me,u_worldWidth:St,u_worldHeight:$t};return(0,Op.jsx)(U,{...Ze,speed:t,frame:a,fragmentShader:uu,mipmaps:["u_image"],uniforms:Pe})});var Tp=E(I(),1);var Mp=E(W(),1),Xe={name:"Default",params:{...w,scale:.8,speed:1,frame:0,colorBack:"#909090",colorHighlight:"#ffffff",highlights:.07,layering:.5,edges:.8,waves:.3,caustic:.1,size:1}},xx={name:"Abstract",params:{...w,fit:"cover",scale:3,speed:1,frame:0,colorBack:"#909090",colorHighlight:"#ffffff",highlights:0,layering:0,edges:1,waves:1,caustic:.4,size:.15}},yx={name:"Streaming",params:{...w,fit:"contain",scale:.4,speed:2,frame:0,colorBack:"#909090",colorHighlight:"#ffffff",highlights:0,layering:0,edges:0,waves:.5,caustic:0,size:.5}},Sx={name:"Slow-mo",params:{...w,fit:"cover",scale:1,speed:.1,frame:0,colorBack:"#909090",colorHighlight:"#ffffff",highlights:.4,layering:0,edges:0,waves:0,caustic:.2,size:.7}},Dp=[Xe,Sx,xx,yx],Rp=(0,Tp.memo)(function({speed:t=Xe.params.speed,frame:a=Xe.params.frame,colorBack:o=Xe.params.colorBack,colorHighlight:l=Xe.params.colorHighlight,image:i="",highlights:r=Xe.params.highlights,layering:n=Xe.params.layering,waves:s=Xe.params.waves,edges:u=Xe.params.edges,caustic:d=Xe.params.caustic,effectScale:p,size:c=p===void 0?Xe.params.size:10/9/p-1/9,fit:h=Xe.params.fit,scale:y=Xe.params.scale,rotation:x=Xe.params.rotation,originX:v=Xe.params.originX,originY:f=Xe.params.originY,offsetX:m=Xe.params.offsetX,offsetY:g=Xe.params.offsetY,worldWidth:_=Xe.params.worldWidth,worldHeight:S=Xe.params.worldHeight,...C}){let b={u_image:i,u_colorBack:B(o),u_colorHighlight:B(l),u_highlights:r,u_layering:n,u_waves:s,u_edges:u,u_caustic:d,u_size:c,u_fit:T[h],u_rotation:x,u_scale:y,u_offsetX:m,u_offsetY:g,u_originX:v,u_originY:f,u_worldWidth:_,u_worldHeight:S};return(0,Mp.jsx)(U,{...C,speed:t,frame:a,fragmentShader:su,mipmaps:["u_image"],uniforms:b})},V);var Vp=E(I(),1);var Np=E(W(),1),Le={name:"Default",params:{...w,fit:"cover",speed:0,frame:0,colorFront:"#94ffaf",colorBack:"#000c38",colorHighlight:"#eaff94",type:"8x8",size:2,colorSteps:2,originalColors:!1,inverted:!1}},bx={name:"Retro",params:{...w,fit:"cover",speed:0,frame:0,colorFront:"#eeeeee",colorBack:"#5452ff",colorHighlight:"#eeeeee",type:"2x2",size:3,colorSteps:1,originalColors:!0,inverted:!1}},Ax={name:"Noise",params:{...w,fit:"cover",speed:0,frame:0,colorFront:"#a2997c",colorBack:"#000000",colorHighlight:"#ededed",type:"random",size:1,colorSteps:1,originalColors:!1,inverted:!1}},Cx={name:"Natural",params:{...w,fit:"cover",speed:0,frame:0,colorFront:"#ffffff",colorBack:"#000000",colorHighlight:"#ffffff",type:"8x8",size:2,colorSteps:5,originalColors:!0,inverted:!1}},Yp=[Le,Ax,bx,Cx],Gp=(0,Vp.memo)(function({speed:t=Le.params.speed,frame:a=Le.params.frame,colorFront:o=Le.params.colorFront,colorBack:l=Le.params.colorBack,colorHighlight:i=Le.params.colorHighlight,image:r="",type:n=Le.params.type,colorSteps:s=Le.params.colorSteps,originalColors:u=Le.params.originalColors,inverted:d=Le.params.inverted,pxSize:p,size:c=p===void 0?Le.params.size:p,fit:h=Le.params.fit,scale:y=Le.params.scale,rotation:x=Le.params.rotation,originX:v=Le.params.originX,originY:f=Le.params.originY,offsetX:m=Le.params.offsetX,offsetY:g=Le.params.offsetY,worldWidth:_=Le.params.worldWidth,worldHeight:S=Le.params.worldHeight,...C}){let b={u_image:r,u_colorFront:B(o),u_colorBack:B(l),u_colorHighlight:B(i),u_type:wi[n],u_pxSize:c,u_colorSteps:s,u_originalColors:u,u_inverted:d,u_fit:T[h],u_rotation:x,u_scale:y,u_offsetX:m,u_offsetY:g,u_originX:v,u_originY:f,u_worldWidth:_,u_worldHeight:S};return(0,Np.jsx)(U,{...C,speed:t,frame:a,fragmentShader:mu,uniforms:b})},V);var Hp=E(I(),1);var Fp=E(W(),1),$={name:"Default",params:{...w,scale:1,fit:"contain",speed:0,frame:0,spread:.6,bias:1,angle:0,perspective:.1,count:35,dispersion:1,dispersionShift:0,dispersionColor:.6,focusCenter:.8,focusEdges:1,swirl:.35,noise:0,noiseFrequency:.25,noiseOffset:0,lensBulge:0,lensCircle:0,grainMixer:0,grainOverlay:0,imageX:0,imageY:0}},wx={name:"Fisheye",params:{...w,scale:1,fit:"contain",speed:0,frame:0,spread:.7,bias:1,angle:0,perspective:.75,count:15,dispersion:1,dispersionShift:0,dispersionColor:.7,focusCenter:.9,focusEdges:1,swirl:1,noise:0,noiseFrequency:.25,noiseOffset:0,lensBulge:.95,lensCircle:1,grainMixer:.5,grainOverlay:0,imageX:0,imageY:0}},Bx={name:"Duotone",params:{...w,fit:"contain",speed:0,frame:0,spread:.1,bias:0,angle:0,perspective:0,count:2,dispersion:1,dispersionShift:0,dispersionColor:.1,focusCenter:0,focusEdges:0,swirl:0,noise:0,noiseFrequency:.25,noiseOffset:0,lensBulge:0,lensCircle:0,grainMixer:.1,grainOverlay:.3,imageX:0,imageY:0}},zx={name:"Smoke",params:{...w,scale:1,fit:"contain",speed:0,frame:0,spread:.65,bias:-1,angle:0,perspective:.4,count:50,dispersion:0,dispersionShift:0,dispersionColor:.31,focusCenter:0,focusEdges:.6,swirl:0,noise:1,noiseFrequency:.35,noiseOffset:.3,lensBulge:0,lensCircle:0,grainMixer:0,grainOverlay:0,imageX:0,imageY:0}},kp=[$,wx,Bx,zx],Qp=(0,Hp.memo)(function({speed:t=$.params.speed,frame:a=$.params.frame,image:o="",spread:l=$.params.spread,bias:i=$.params.bias,angle:r=$.params.angle,perspective:n=$.params.perspective,count:s=$.params.count,dispersion:u=$.params.dispersion,dispersionShift:d=$.params.dispersionShift,dispersionColor:p=$.params.dispersionColor,focusCenter:c=$.params.focusCenter,focusEdges:h=$.params.focusEdges,swirl:y=$.params.swirl,noise:x=$.params.noise,noiseFrequency:v=$.params.noiseFrequency,noiseOffset:f=$.params.noiseOffset,lensBulge:m=$.params.lensBulge,lensCircle:g=$.params.lensCircle,grainMixer:_=$.params.grainMixer,grainOverlay:S=$.params.grainOverlay,imageX:C=$.params.imageX,imageY:b=$.params.imageY,fit:z=$.params.fit,scale:M=$.params.scale,rotation:O=$.params.rotation,originX:Y=$.params.originX,originY:k=$.params.originY,offsetX:xe=$.params.offsetX,offsetY:me=$.params.offsetY,worldWidth:ye=$.params.worldWidth,worldHeight:Ve=$.params.worldHeight,...St}){let $t={u_image:o,u_spread:l,u_bias:i,u_angle:r,u_perspective:n,u_count:s,u_dispersion:u,u_dispersionShift:d,u_dispersionColor:p,u_focusCenter:c,u_focusEdges:h,u_swirl:y,u_noise:x,u_noiseFrequency:v,u_noiseOffset:f,u_lensBulge:m,u_lensCircle:g,u_grainMixer:_,u_grainOverlay:S,u_imageX:C,u_imageY:b,u_fit:T[z],u_rotation:O,u_scale:M,u_offsetX:xe,u_offsetY:me,u_originX:Y,u_originY:k,u_worldWidth:ye,u_worldHeight:Ve};return(0,Fp.jsx)(U,{...St,speed:t,frame:a,fragmentShader:du,mipmaps:["u_image"],uniforms:$t})},V);var $a=E(I(),1);var Ra="data:image/gif;base64,R0lGODlhAQABAAAAACH5BAEKAAEALAAAAAABAAEAAAICTAEAOw==";var Ox=e=>typeof e=="object"&&typeof e.then=="function",qp=[];function Ex(e,t){if(e===t)return!0;if(!e||!t)return!1;let a=e.length;if(t.length!==a)return!1;for(let o=0;o<a;o++)if(e[o]!==t[o])return!1;return!0}function Ux(e,t=null){t===null&&(t=[e]);for(let o of qp)if(Ex(t,o.keys)){if(Object.prototype.hasOwnProperty.call(o,"error"))throw o.error;if(Object.prototype.hasOwnProperty.call(o,"response"))return o.response;throw o.promise}let a={keys:t,promise:(Ox(e)?e:e(...t)).then(o=>{a.response=o}).catch(o=>a.error=o)};throw qp.push(a),a.promise}var _l=(e,t)=>Ux(e,t);var Xp=E(W(),1),$e={name:"Default",params:{...w,scale:.75,speed:1,frame:0,contour:.5,angle:0,noise:0,innerGlow:.5,outerGlow:.5,colorBack:"#000000",colors:["#11206a","#1f3ba2","#2f63e7","#6bd7ff","#ffe679","#ff991e","#ff4c00"]}},Tx={name:"Sepia",params:{...w,scale:.75,speed:.5,frame:0,contour:.5,angle:0,noise:.75,innerGlow:.5,outerGlow:.5,colorBack:"#000000",colors:["#997F45","#ffffff"]}},Lp=[$e,Tx],Ip=(0,$a.memo)(function({speed:t=$e.params.speed,frame:a=$e.params.frame,image:o="",contour:l=$e.params.contour,angle:i=$e.params.angle,noise:r=$e.params.noise,innerGlow:n=$e.params.innerGlow,outerGlow:s=$e.params.outerGlow,colorBack:u=$e.params.colorBack,colors:d=$e.params.colors,suspendWhenProcessingImage:p=!1,fit:c=$e.params.fit,offsetX:h=$e.params.offsetX,offsetY:y=$e.params.offsetY,originX:x=$e.params.originX,originY:v=$e.params.originY,rotation:f=$e.params.rotation,scale:m=$e.params.scale,worldHeight:g=$e.params.worldHeight,worldWidth:_=$e.params.worldWidth,...S}){let C=typeof o=="string"?o:o.src,[b,z]=(0,$a.useState)(Ra),M;p&&typeof window<"u"?M=_l(()=>Rr(C).then(Y=>URL.createObjectURL(Y.blob)),[C,"heatmap"]):M=b,(0,$a.useLayoutEffect)(()=>{if(p)return;if(!C){z(Ra);return}let Y,k=!0;return Rr(C).then(xe=>{k&&(Y=URL.createObjectURL(xe.blob),z(Y))}),()=>{k=!1}},[C,p]);let O=(0,$a.useMemo)(()=>({u_image:M,u_contour:l,u_angle:i,u_noise:r,u_innerGlow:n,u_outerGlow:s,u_colorBack:B(u),u_colors:d.map(B),u_colorsCount:d.length,u_fit:T[c],u_offsetX:h,u_offsetY:y,u_originX:x,u_originY:v,u_rotation:f,u_scale:m,u_worldHeight:g,u_worldWidth:_}),[t,a,l,i,r,n,s,d,u,M,c,h,y,x,v,f,m,g,_]);return(0,Xp.jsx)(U,{...S,speed:t,frame:a,fragmentShader:gu,mipmaps:["u_image"],uniforms:O})},V);var xl=E(I(),1);var jp=E(W(),1),Me={name:"Default",params:{...w,scale:.6,speed:1,frame:0,colorBack:"#AAAAAC",colorTint:"#ffffff",distortion:.07,repetition:2,shiftRed:.3,shiftBlue:.3,contour:.4,softness:.1,angle:70,shape:"diamond"}},Mx={name:"Noir",params:{...w,scale:.6,speed:1,frame:0,colorBack:"#000000",colorTint:"#606060",softness:.45,repetition:1.5,shiftRed:0,shiftBlue:0,distortion:0,contour:0,angle:90,shape:"diamond"}},Dx={name:"Backdrop",params:{...w,speed:1,frame:0,scale:1,colorBack:"#AAAAAC",colorTint:"#ffffff",softness:.05,repetition:1.5,shiftRed:.3,shiftBlue:.3,distortion:.1,contour:.4,shape:"none",angle:90,worldWidth:0,worldHeight:0}},Rx={name:"Stripes",params:{...w,speed:1,frame:0,scale:.6,colorBack:"#000000",colorTint:"#2c5d72",softness:.8,repetition:6,shiftRed:1,shiftBlue:-1,distortion:.4,contour:.4,shape:"circle",angle:0}},Kp=[Me,Mx,Dx,Rx],Zp=(0,xl.memo)(function({colorBack:t=Me.params.colorBack,colorTint:a=Me.params.colorTint,speed:o=Me.params.speed,frame:l=Me.params.frame,image:i="",contour:r=Me.params.contour,distortion:n=Me.params.distortion,softness:s=Me.params.softness,repetition:u=Me.params.repetition,shiftRed:d=Me.params.shiftRed,shiftBlue:p=Me.params.shiftBlue,angle:c=Me.params.angle,shape:h=Me.params.shape,suspendWhenProcessingImage:y=!1,fit:x=Me.params.fit,scale:v=Me.params.scale,rotation:f=Me.params.rotation,originX:m=Me.params.originX,originY:g=Me.params.originY,offsetX:_=Me.params.offsetX,offsetY:S=Me.params.offsetY,worldWidth:C=Me.params.worldWidth,worldHeight:b=Me.params.worldHeight,...z}){let M=typeof i=="string"?i:i.src,[O,Y]=(0,xl.useState)(Ra),k;y&&typeof window<"u"&&M?k=_l(()=>Vr(M).then(me=>URL.createObjectURL(me.pngBlob)),[M,"liquid-metal"]):k=O,(0,xl.useLayoutEffect)(()=>{if(y)return;if(!M){Y(Ra);return}let me,ye=!0;return Vr(M).then(Ve=>{ye&&(me=URL.createObjectURL(Ve.pngBlob),Y(me))}),()=>{ye=!1}},[M,y]);let xe={u_colorBack:B(t),u_colorTint:B(a),u_image:k,u_contour:r,u_distortion:n,u_softness:s,u_repetition:u,u_shiftRed:d,u_shiftBlue:p,u_angle:c,u_isImage:!!i,u_shape:vu[h],u_fit:T[x],u_scale:v,u_rotation:f,u_offsetX:_,u_offsetY:S,u_originX:m,u_originY:g,u_worldWidth:C,u_worldHeight:b};return(0,jp.jsx)(U,{...z,speed:o,frame:l,fragmentShader:hu,mipmaps:["u_image"],uniforms:xe})});var Pp=E(I(),1);var Wp=E(W(),1),Ae={name:"Default",params:{...w,fit:"cover",speed:0,frame:0,colorBack:"#f2f1e8",colorFront:"#2b2b2b",size:.5,radius:1.25,contrast:.4,originalColors:!1,inverted:!1,grainMixer:.2,grainOverlay:.2,grainSize:.5,grid:"hex",type:"gooey"}},Vx={name:"LED screen",params:{...w,fit:"cover",speed:0,frame:0,colorBack:"#000000",colorFront:"#29ff7b",size:.5,radius:1.5,contrast:.3,originalColors:!1,inverted:!1,grainMixer:0,grainOverlay:0,grainSize:.5,grid:"square",type:"soft"}},Nx={name:"Mosaic",params:{...w,fit:"cover",speed:0,frame:0,colorBack:"#000000",colorFront:"#b2aeae",size:.6,radius:2,contrast:.01,originalColors:!0,inverted:!1,grainMixer:0,grainOverlay:0,grainSize:.5,grid:"hex",type:"classic"}},Yx={name:"Round and square",params:{...w,fit:"cover",speed:0,frame:0,colorBack:"#141414",colorFront:"#ff8000",size:.8,radius:1,contrast:1,originalColors:!1,inverted:!0,grainMixer:.05,grainOverlay:.3,grainSize:.5,grid:"square",type:"holes"}},Jp=[Ae,Vx,Nx,Yx],$p=(0,Pp.memo)(function({speed:t=Ae.params.speed,frame:a=Ae.params.frame,colorFront:o=Ae.params.colorFront,colorBack:l=Ae.params.colorBack,image:i="",size:r=Ae.params.size,radius:n=Ae.params.radius,contrast:s=Ae.params.contrast,originalColors:u=Ae.params.originalColors,inverted:d=Ae.params.inverted,grainMixer:p=Ae.params.grainMixer,grainOverlay:c=Ae.params.grainOverlay,grainSize:h=Ae.params.grainSize,grid:y=Ae.params.grid,type:x=Ae.params.type,fit:v=Ae.params.fit,scale:f=Ae.params.scale,rotation:m=Ae.params.rotation,originX:g=Ae.params.originX,originY:_=Ae.params.originY,offsetX:S=Ae.params.offsetX,offsetY:C=Ae.params.offsetY,worldWidth:b=Ae.params.worldWidth,worldHeight:z=Ae.params.worldHeight,...M}){let O={u_image:i,u_colorFront:B(o),u_colorBack:B(l),u_size:r,u_radius:n,u_contrast:s,u_originalColors:u,u_inverted:d,u_grainMixer:p,u_grainOverlay:c,u_grainSize:h,u_grid:yu[y],u_type:xu[x],u_fit:T[v],u_rotation:m,u_scale:f,u_offsetX:S,u_offsetY:C,u_originX:g,u_originY:_,u_worldWidth:b,u_worldHeight:z};return(0,Wp.jsx)(U,{...M,speed:t,frame:a,fragmentShader:_u,uniforms:O})},V);var e0=E(I(),1);var t0=E(W(),1),P={name:"Default",params:{...w,scale:1,fit:"cover",speed:0,frame:0,colorBack:"#fbfaf5",colorC:"#00b4ff",colorM:"#fc519f",colorY:"#ffd800",colorK:"#231f20",size:.2,contrast:1,softness:1,grainSize:.5,grainMixer:0,grainOverlay:0,gridNoise:.2,floodC:.15,floodM:0,floodY:0,floodK:0,gainC:.3,gainM:0,gainY:.2,gainK:0,type:"ink"}},Gx={name:"Drops",params:{...w,scale:1,fit:"cover",speed:0,frame:0,colorBack:"#eeefd7",colorC:"#00b2ff",colorM:"#fc4f4f",colorY:"#ffd900",colorK:"#231f20",size:.88,contrast:1.15,softness:0,grainSize:.01,grainMixer:.05,grainOverlay:.25,gridNoise:.5,floodC:.15,floodM:0,floodY:0,floodK:0,gainC:1,gainM:.44,gainY:-1,gainK:0,type:"ink"}},Hx={name:"Newspaper",params:{...w,scale:1,fit:"cover",speed:0,frame:0,colorBack:"#f2f1e8",colorC:"#7a7a75",colorM:"#7a7a75",colorY:"#7a7a75",colorK:"#231f20",size:.01,contrast:2,softness:.2,grainSize:0,grainMixer:0,grainOverlay:.2,gridNoise:.6,floodC:0,floodM:0,floodY:0,floodK:.1,gainC:-.17,gainM:-.45,gainY:-.45,gainK:0,type:"dots"}},Fx={name:"Vintage",params:{...w,scale:1,fit:"cover",speed:0,frame:0,colorBack:"#fffaf0",colorC:"#59afc5",colorM:"#d8697c",colorY:"#fad85c",colorK:"#2d2824",size:.2,contrast:1.25,softness:.4,grainSize:.5,grainMixer:.15,grainOverlay:.1,gridNoise:.45,floodC:.15,floodM:0,floodY:0,floodK:0,gainC:.3,gainM:0,gainY:.2,gainK:0,type:"sharp"}},a0=[P,Gx,Hx,Fx],o0=(0,e0.memo)(function({speed:t=P.params.speed,frame:a=P.params.frame,colorBack:o=P.params.colorBack,colorC:l=P.params.colorC,colorM:i=P.params.colorM,colorY:r=P.params.colorY,colorK:n=P.params.colorK,image:s="",size:u=P.params.size,contrast:d=P.params.contrast,softness:p=P.params.softness,grainSize:c=P.params.grainSize,grainMixer:h=P.params.grainMixer,grainOverlay:y=P.params.grainOverlay,gridNoise:x=P.params.gridNoise,floodC:v=P.params.floodC,floodM:f=P.params.floodM,floodY:m=P.params.floodY,floodK:g=P.params.floodK,gainC:_=P.params.gainC,gainM:S=P.params.gainM,gainY:C=P.params.gainY,gainK:b=P.params.gainK,type:z=P.params.type,fit:M=P.params.fit,scale:O=P.params.scale,rotation:Y=P.params.rotation,originX:k=P.params.originX,originY:xe=P.params.originY,offsetX:me=P.params.offsetX,offsetY:ye=P.params.offsetY,worldWidth:Ve=P.params.worldWidth,worldHeight:St=P.params.worldHeight,...$t}){let Ze={u_image:s,u_noiseTexture:Ne(),u_colorBack:B(o),u_colorC:B(l),u_colorM:B(i),u_colorY:B(r),u_colorK:B(n),u_size:u,u_contrast:d,u_softness:p,u_grainSize:c,u_grainMixer:h,u_grainOverlay:y,u_gridNoise:x,u_floodC:v,u_floodM:f,u_floodY:m,u_floodK:g,u_gainC:_,u_gainM:S,u_gainY:C,u_gainK:b,u_type:bu[z],u_fit:T[M],u_rotation:Y,u_scale:O,u_offsetX:me,u_offsetY:ye,u_originX:k,u_originY:xe,u_worldWidth:Ve,u_worldHeight:St};return(0,t0.jsx)(U,{...$t,speed:t,frame:a,fragmentShader:Su,uniforms:Ze})},V);var yl=E(I(),1);var l0=E(W(),1),Oe={name:"Default",params:{...w,scale:.6,speed:1,frame:0,colorBack:"#f0efea",colorInner:"#fafaf5",colors:["#333333","#e7e6df"],outerGlow:.55,innerGlow:1,innerDistortion:.8,outerDistortion:.6,offset:0,angle:0,size:.8,shape:"diamond"}},kx={name:"Fluorescent",params:{...w,scale:.6,speed:1,frame:0,colorBack:"#000000",colorInner:"#000000",colors:["#2fb64c","#cdff61","#ffffff"],outerGlow:0,innerGlow:1,innerDistortion:1,outerDistortion:.8,offset:0,angle:0,size:.8,shape:"diamond"}},Qx={name:"Fire",params:{...w,scale:.6,speed:1,frame:0,colorBack:"#000000",colorInner:"#000000",colors:["#fe5b16","#f7ff61","#ffffff"],outerGlow:1,innerGlow:.65,innerDistortion:.6,outerDistortion:.8,offset:0,angle:0,size:.8,shape:"diamond"}},qx={name:"Infrared",params:{...w,scale:.6,speed:.5,frame:0,colorBack:"#cd28dc",colorInner:"#00000000",colors:["#ff9900","#fff67a","#dcff52","#00ffbb","#0077ff"],outerGlow:1,innerGlow:1,innerDistortion:1,outerDistortion:1,offset:.2,angle:0,size:1,shape:"diamond"}},i0=[Oe,Qx,kx,qx],r0=(0,yl.memo)(function({colorBack:t=Oe.params.colorBack,colors:a=Oe.params.colors,speed:o=Oe.params.speed,frame:l=Oe.params.frame,image:i="",innerDistortion:r=Oe.params.innerDistortion,outerDistortion:n=Oe.params.outerDistortion,outerGlow:s=Oe.params.outerGlow,innerGlow:u=Oe.params.innerGlow,colorInner:d=Oe.params.colorInner,offset:p=Oe.params.offset,angle:c=Oe.params.angle,size:h=Oe.params.size,shape:y=Oe.params.shape,suspendWhenProcessingImage:x=!1,fit:v=Oe.params.fit,scale:f=Oe.params.scale,rotation:m=Oe.params.rotation,originX:g=Oe.params.originX,originY:_=Oe.params.originY,offsetX:S=Oe.params.offsetX,offsetY:C=Oe.params.offsetY,worldWidth:b=Oe.params.worldWidth,worldHeight:z=Oe.params.worldHeight,...M}){let O=typeof i=="string"?i:i.src,[Y,k]=(0,yl.useState)(Ra),xe;x&&typeof window<"u"&&O?xe=_l(()=>Nr(O).then(ye=>URL.createObjectURL(ye.pngBlob)),[O,"gemSmoke"]):xe=Y,(0,yl.useLayoutEffect)(()=>{if(x)return;if(!O){k(Ra);return}let ye,Ve=!0;return Nr(O).then(St=>{Ve&&(ye=URL.createObjectURL(St.pngBlob),k(ye))}),()=>{Ve=!1}},[O,x]);let me={u_colors:a.map(B),u_colorsCount:a.length,u_colorBack:B(t),u_image:xe,u_innerDistortion:r,u_outerDistortion:n,u_outerGlow:s,u_innerGlow:u,u_colorInner:B(d),u_offset:p,u_angle:c,u_size:h,u_isImage:!!i,u_shape:wu[y],u_fit:T[v],u_scale:f,u_rotation:m,u_offsetX:S,u_offsetY:C,u_originX:g,u_originY:_,u_worldWidth:b,u_worldHeight:z};return(0,l0.jsx)(U,{...M,speed:o,frame:l,fragmentShader:Cu,mipmaps:["u_image"],uniforms:me})},V);var ws=E(I()),p2=E(d2());window.paper={shaders:Ou,createElement:ws.createElement,createRoot:p2.createRoot,Suspense:ws.Suspense};})();
